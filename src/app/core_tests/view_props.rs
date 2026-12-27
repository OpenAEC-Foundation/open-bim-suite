use suite_app::app::common::view_props::*;
use crate::app::{App, Message};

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
    fn a_view_renamed_has_its_name_back_after_undo() {
        let (mut app, plan) = app_with_plan();
        let was = app.document.view_name(&plan).unwrap().to_string();
        type_in(&mut app, ViewField::Name, "Other");
        let _ = app.update(Message::ViewFieldDone);
        assert_eq!(app.document.view_name(&plan), Some("Other"));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_name(&plan), Some(was.as_str()));
        let _ = app.update(Message::Redo);
        assert_eq!(app.document.view_name(&plan), Some("Other"));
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
        // (a plan may look down to a height over its level, but not to one over its cut)
        type_in(&mut app, ViewField::Depth, "-3");
        assert_eq!(app.document.plan(&plan).unwrap().depth, 0.5);
        let _ = app.update(Message::ViewFieldDone);
        assert_eq!(app.view_field_text(&plan, ViewField::Cut), "2.500");
        assert_eq!(app.view_field_text(&plan, ViewField::Depth), "0.500");
    }

    /// Types `typed` in a field of the View section letter by letter, as its text field sends it.
    fn by_letter(app: &mut App, field: ViewField, typed: &str) {
        for end in 1..=typed.len() {
            let _ = app.update(Message::ViewTyping(field, typed[..end].into()));
        }
    }

    #[test]
    fn a_number_typed_for_a_view_waits_until_its_field_is_done_and_is_one_step() {
        let (mut app, plan) = app_with_plan();
        app.keep_model_history();
        let numbers = |app: &App| app.document.plan(&plan).map(|p| (p.scale, p.cut, p.depth)).unwrap();
        let was = numbers(&app);
        assert_eq!((was.0, was.1), (50.0, 1.2));
        // never 1 : 2 or 1 : 25 in between, nor a plan cut at 2 m
        by_letter(&mut app, ViewField::Scale, "250");
        assert_eq!(numbers(&app), was);
        assert_eq!(app.view_field_text(&plan, ViewField::Scale), "250", "the field keeps it");
        let _ = app.update(Message::ViewFieldDone);
        assert_eq!(numbers(&app), (250.0, was.1, was.2));
        // another field begun: the first is used, the other waits, and is used before something
        // else is done
        by_letter(&mut app, ViewField::Cut, "2,5");
        by_letter(&mut app, ViewField::Depth, "0,5");
        assert_eq!(numbers(&app), (250.0, 2.5, was.2));
        let _ = app.update(Message::Tick);
        assert_eq!(numbers(&app), (250.0, 2.5, was.2), "the time does not use it");
        let _ = app.update(Message::LayersQuery(String::new()));
        assert_eq!(numbers(&app), (250.0, 2.5, 0.5));
        // each is one step to take back
        for left in [(250.0, 2.5, was.2), (250.0, was.1, was.2), was] {
            let _ = app.update(Message::Undo);
            assert_eq!(numbers(&app), left);
        }
        // Escape drops what is typed, in the field and in the window; what is no height is not used
        for drop in [Message::ViewFieldDrop, Message::Escape] {
            by_letter(&mut app, ViewField::Cut, "2,5");
            let _ = app.update(drop);
            assert_eq!(app.view_field_text(&plan, ViewField::Cut), "1.200");
            let _ = app.update(Message::ViewFieldDone);
            assert_eq!(numbers(&app), was);
        }
        by_letter(&mut app, ViewField::Cut, "high");
        let _ = app.update(Message::ViewFieldDone);
        assert_eq!(numbers(&app), was);
        assert_eq!(app.view_field_text(&plan, ViewField::Cut), "1.200", "the field shows the height in use");
    }

    #[test]
    fn what_waits_for_a_view_is_used_on_that_view_when_another_opens() {
        let (mut app, plan) = app_with_plan();
        let level = app.document.levels()[1].path.clone();
        let other = app.document.add_plan(&level).unwrap();
        by_letter(&mut app, ViewField::Cut, "2,5");
        let _ = app.update(Message::OpenPlan(Arc::from(other.as_str())));
        let cut = |path: &str| app.document.plan(path).unwrap().cut;
        assert_eq!((cut(&plan), cut(&other)), (2.5, 1.2));
        // looked at only, nothing is used, and nothing waits for ever
        by_letter(&mut app, ViewField::Cut, "2,5");
        app.annotates = false;
        let _ = app.update(Message::LayersQuery(String::new()));
        assert_eq!(app.document.plan(&other).unwrap().cut, 1.2);
    }

    #[test]
    fn a_name_typed_letter_by_letter_is_one_step() {
        let (mut app, plan) = app_with_plan();
        app.keep_model_history();
        let was = app.document.view_name(&plan).unwrap().to_string();
        by_letter(&mut app, ViewField::Name, "Hall");
        assert_eq!(app.document.view_name(&plan), Some("Hall"), "a name follows its letters");
        let _ = app.update(Message::ViewFieldDone);
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_name(&plan), Some(was.as_str()));
    }

    /// In the pane itself: a letter typed in the field of the cut height waits, and a click beside
    /// the field says that it is left.
    #[test]
    fn the_field_of_a_cut_height_says_when_it_is_left() {
        let (app, _) = app_with_plan();
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        ui.click("1200").expect("the field shows the cut height");
        let _ = ui.typewrite("5");
        ui.click("View depth (mm)").expect("its label");
        let said: Vec<Message> = ui.into_messages().filter(|m| matches!(m, Message::ViewTyping(..) | Message::ViewField(..) | Message::ViewFieldDone)).collect();
        assert!(matches!(said.as_slice(), [Message::ViewTyping(ViewField::Cut, _), Message::ViewFieldDone]), "{said:?}");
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

    /// The room of the layers tests with three spaces (a hall and two kitchens, 2.6 m high) on a
    /// layer of their own, and a spatial zone over all of it.
    fn model_with_spaces() -> Arc<crate::model::Model> {
        model_with(true)
    }

    /// The same, with the three rooms or with the zone alone.
    fn model_with(rooms: bool) -> Arc<crate::model::Model> {
        use crate::model::{Layer, Model};
        let mut layers = crate::app::core_tests::layers::tests::room().layers.clone();
        let boxes = |name: &str, class: &str, boxes: &[(u64, [f32; 3], [f32; 3], &str)]| {
            let mut layer = Layer { name: name.into(), hidden: true, ..Layer::default() };
            for &(id, [x0, y0, z0], [x1, y1, z1], label) in boxes {
                let base = (layer.positions.len() / 3) as u32;
                for z in [z0, z1] {
                    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                        layer.positions.extend([x, y, z]);
                    }
                }
                let first = layer.indices.len() as u32;
                for t in [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]] {
                    layer.indices.extend(t.map(|i| base + i));
                }
                layer.elements.push((id, first, 36));
                layer.props.push((id, serde_json::json!({"IfcType": class, "Name": label, "Department": if label == "Hall" { "Common" } else { "Care" }}).to_string()));
            }
            layer
        };
        if rooms {
            layers.push(boxes("Spaces: 00", "IfcSpace", &[(31, [0.0, 0.0, 0.0], [5.0, 5.0, 2.6], "Kitchen"), (32, [5.0, 0.0, 0.0], [8.0, 2.5, 2.6], "Hall"), (33, [5.0, 2.5, 0.0], [8.0, 5.0, 2.6], "Kitchen")]));
        }
        layers.push(boxes("Spaces: zones", "IfcSpatialZone", &[(41, [0.0, 0.0, 0.0], [8.0, 5.0, 2.6], "Gross")]));
        let mut model = Model::new(std::path::PathBuf::from("rooms.ifc"), "IFC", layers.iter().cloned().collect());
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        Arc::new(model)
    }

    #[test]
    fn a_colour_scheme_picked_fills_the_rooms_of_the_plan_and_puts_its_legend_beside_it() {
        let mut app = App::default();
        app.set_model(model_with_spaces());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = app.document.plans()[0].path.clone();
        app.cut_view(&plan);
        assert!(app.document.view_fills(&plan).next().is_none(), "no scheme, no fills");
        // the right pane offers the parameters of the rooms
        assert!(shows(&app, "Colour scheme"));
        type_in(&mut app, ViewField::ColourScheme, "Name");
        assert_eq!(app.view_field_text(&plan, ViewField::ColourScheme), "Name");
        // three rooms and a swatch for each of the two names
        assert_eq!(app.document.view_fills(&plan).count(), 3 + 2);
        let tags: Vec<String> = app.document.view_tags(&plan).iter().map(|n| n.text.clone()).collect();
        assert_eq!(tags.len(), 3, "{tags:?}");
        assert_eq!(tags[0], "Name");
        assert!(tags[1].starts_with("Hall") && tags[2].starts_with("Kitchen"), "{tags:?}");
        // to the right of the drawing
        let right = app.cuts[&plan].extent.map(|(_, hi)| f64::from(hi[0])).unwrap();
        assert!(app.document.view_tags(&plan).iter().all(|n| n.at[0] > right), "the legend stands right of x = {right}");
        // the scheme is kept in the file
        assert!(serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains("colourScheme"));
        assert!(shows(&app, "Colour scheme of"));
        // by another parameter: other values; of the areas: the one zone
        type_in(&mut app, ViewField::ColourScheme, "Department");
        assert!(app.document.view_tags(&plan).iter().any(|n| n.text.starts_with("Common")));
        type_in(&mut app, ViewField::ColourSchemeOf, "areas");
        assert_eq!(app.document.view_fills(&plan).count(), 1 + 1);
        // a cut above the rooms colours none, and the legend goes with them
        type_in(&mut app, ViewField::ColourSchemeOf, "rooms");
        type_in(&mut app, ViewField::Cut, "2.8");
        assert!(app.document.view_fills(&plan).next().is_none() && app.document.view_tags(&plan).is_empty());
        // taken away
        type_in(&mut app, ViewField::Cut, "1.2");
        assert_eq!(app.document.view_fills(&plan).count(), 3 + 2);
        type_in(&mut app, ViewField::ColourScheme, "");
        assert!(app.document.view_fills(&plan).next().is_none() && app.document.view_tags(&plan).is_empty());
        assert!(!serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains("colourScheme"));
    }

    #[test]
    fn a_model_with_areas_and_no_rooms_has_its_area_plan_coloured() {
        let mut app = App::default();
        app.set_model(model_with(false));
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = app.document.plans()[0].path.clone();
        app.cut_view(&plan);
        assert!(shows(&app, "Colour scheme"), "the parameters of the areas are offered");
        type_in(&mut app, ViewField::ColourScheme, "Name");
        assert_eq!(app.view_field_text(&plan, ViewField::ColourSchemeOf), "areas");
        assert_eq!(app.document.view_fills(&plan).count(), 1 + 1, "the area and its swatch");
        assert!(app.document.view_tags(&plan).iter().any(|n| n.text.starts_with("Gross")));
        // one step back, no colours
        let _ = app.update(Message::Undo);
        assert!(app.document.colour_scheme(&plan).is_none() && app.document.view_fills(&plan).next().is_none());
    }

    #[test]
    fn a_value_of_a_colour_scheme_takes_the_colour_typed_and_gives_it_back() {
        let mut app = App::default();
        app.set_model(model_with_spaces());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan: Arc<str> = Arc::from(app.document.plans()[0].path.as_str());
        app.cut_view(&plan);
        type_in(&mut app, ViewField::ColourScheme, "Name");
        let filled = |app: &App, colour: [u8; 3]| app.document.view_fills(&plan).filter(|f| f.color == colour).count();
        let kitchen = app.scheme_rows[&*plan].iter().find(|r| r.value == "Kitchen").expect("a row").clone();
        let (usual, own) = (kitchen.color, [1, 2, 200]);
        assert_eq!(filled(&app, usual), kitchen.count + 1, "its rooms and its swatch");
        assert!(shows(&app, "Kitchen"));
        // while it is no colour yet the field keeps it, and nothing changes
        let typed = |app: &mut App, text: &str| drop(app.update(Message::SchemeColour(plan.clone(), "Kitchen".into(), text.into())));
        typed(&mut app, "#0102c");
        assert_eq!((app.scheme_colour_text(&plan, &kitchen).as_str(), filled(&app, usual)), ("#0102c", kitchen.count + 1));
        typed(&mut app, "#0102c8");
        assert_eq!((filled(&app, usual), filled(&app, own)), (0, kitchen.count + 1));
        let row = app.scheme_rows[&*plan].iter().find(|r| r.value == "Kitchen").unwrap().clone();
        assert_eq!(app.scheme_colour_text(&plan, &row), "#0102c8");
        // it is kept in the file, and is one step to take back
        assert!(serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap().contains("Kitchen"));
        let _ = app.update(Message::Undo);
        assert_eq!((filled(&app, usual), filled(&app, own)), (kitchen.count + 1, 0));
        let _ = app.update(Message::Redo);
        assert_eq!(filled(&app, own), kitchen.count + 1);
        // nothing typed: the usual colour
        typed(&mut app, "");
        assert_eq!(filled(&app, usual), kitchen.count + 1);
    }

    #[test]
    fn the_legend_of_a_colour_scheme_is_a_view_of_its_own_that_goes_on_the_sheet_and_follows_the_plan() {
        let mut app = App::default();
        app.set_model(model_with_spaces());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = app.document.plans()[0].path.clone();
        app.cut_view(&plan);
        let sheet = app.document.add_sheet("Rooms");
        app.place_on_sheet(&sheet, &plan);
        type_in(&mut app, ViewField::ColourScheme, "Name");
        assert_eq!(app.view_field_text(&plan, ViewField::ColourLegend), "beside");
        type_in(&mut app, ViewField::ColourLegend, "own");
        // the plan keeps its rooms, the legend has its swatches and its words
        let legend = app.document.plans().iter().find(|p| p.presentation["legend"]["colours_of"] == plan.as_str()).map(|p| p.path.clone()).expect("a view of its own");
        assert_eq!((app.document.view_fills(&plan).count(), app.document.view_tags(&plan).len()), (3, 0));
        assert_eq!((app.document.view_fills(&legend).count(), app.document.view_tags(&legend).len()), (2, 3));
        // it lies on the sheet of the plan, whole
        let placed = app.document.sheet(&sheet).unwrap().views.iter().find(|v| v.plan == legend).expect("on the sheet").at;
        let (lo, hi) = app.document.plan(&legend).unwrap().crop.unwrap();
        assert!(placed[0] + lo[0] > 0.2 && placed[0] + hi[0] < 0.42 && placed[1] + hi[1] < 0.297, "{placed:?} {lo:?} {hi:?}");
        assert!(app.document.view_tags(&legend).iter().all(|n| (lo[1]..=hi[1]).contains(&n.at[1])));
        // another parameter: the legend says that
        type_in(&mut app, ViewField::ColourScheme, "Department");
        assert!(app.document.view_tags(&legend).iter().any(|n| n.text.starts_with("Common")));
        // none at all, and beside the drawing again
        type_in(&mut app, ViewField::ColourLegend, "none");
        assert!(app.document.view_tags(&plan).is_empty() && app.document.view_fills(&plan).count() == 3);
        type_in(&mut app, ViewField::ColourLegend, "beside");
        assert_eq!(app.document.view_tags(&plan).len(), 3);
        // taking it away and undoing it brings back what there was
        let _ = app.update(Message::Undo);
        assert_eq!(app.view_field_text(&plan, ViewField::ColourLegend), "none");
    }

    #[test]
    fn the_view_section_has_fields_for_what_can_be_typed() {
        let (mut app, _) = app_with_plan();
        assert!(shows(&app, "Cut height (mm)"));
        assert!(shows(&app, "View depth (mm)"));
        let _ = app.update(Message::SelectTab(0));
        assert!(shows(&app, "3D view"));
        assert!(!shows(&app, "Cut height (mm)"), "the 3D view has none");
    }
}
