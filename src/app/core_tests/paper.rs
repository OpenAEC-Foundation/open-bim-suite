use suite_app::app::drawings::paper::*;
use crate::app::{App, Message};
use crate::document::{PAPERS};
use crate::drawing2d::clip;
use iced::keyboard;
use iced::mouse;
use iced::widget::canvas::{self};
use iced::{Point, Rectangle, Size};
use openaec_ui::Language;
use std::sync::Arc;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::DocTab;
    use iced::Vector;
    use crate::model::{Layer, Model};
    use std::path::PathBuf;

    /// A room of 8 x 5 m with walls 3 m high, levels at 0 and 3.
    fn room() -> Arc<Model> {
        let positions = vec![0.,0.,0., 8.,0.,0., 8.,5.,0., 0.,5.,0., 0.,0.,3., 8.,0.,3., 8.,5.,3., 0.,5.,3.];
        let indices = vec![0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7];
        let layer = Layer { name: "Walls".into(), positions, indices, ..Layer::default() };
        let mut model = Model::new(PathBuf::from("room.rvt"), "Revit", vec![layer]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        Arc::new(model)
    }

    fn app_with_plan() -> (App, Arc<str>) {
        let mut app = App::default();
        app.set_model(room());
        let level = Arc::<str>::from(app.document.levels()[0].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let plan = Arc::<str>::from(app.document.plans()[0].path.as_str());
        (app, plan)
    }

    /// The app with a sheet holding the plan, and the sheet's canvas program.
    fn sheet_with_plan(tool: bool) -> (App, Arc<str>, Arc<str>, PaperDrawing) {
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), plan.clone()));
        app.dimension_tool = tool;
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        (app, sheet, plan, drawing)
    }

    #[test]
    fn pile_legend_can_be_placed_on_two_sheets_from_the_sheet_panel() {
        let (mut app, first, _, _) = sheet_with_plan(false);
        let _ = app.update(Message::PlacePileLegend(first.clone(), "Pile legend"));
        let legend = app.document.sheet(&first).unwrap().views[1].plan.clone();
        assert_eq!(app.document.view_drawing(&legend), Some("pile-schedule"));
        assert_eq!(app.active_doc_sheet.as_deref(), Some(first.as_ref()));
        assert_eq!(app.sheet_pick, Some(SheetPick::View(1)));
        let _ = app.update(Message::NewSheet("Second sheet"));
        let second = Arc::<str>::from(app.active_doc_sheet.as_deref().unwrap());
        let _ = app.update(Message::PlacePileLegend(second.clone(), "Pile legend"));
        assert_eq!(app.document.sheet(&second).unwrap().views[0].plan, legend);
        assert_eq!(app.sheet_pick, Some(SheetPick::View(0)));
    }

    #[test]
    fn general_notes_stand_on_a_sheet_with_lines_of_ones_own() {
        let (mut app, sheet, _, _) = sheet_with_plan(false);
        let _ = app.update(Message::PlaceGeneralNotes(sheet.clone(), "General notes"));
        let [_, notes] = &app.document.sheet(&sheet).unwrap().views[..] else { panic!() };
        let view: Arc<str> = notes.plan.as_str().into();
        let said = |app: &App| app.document.view_tags(&view).iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        assert!(said(&app).contains(&"in millimetres".to_string()), "{:?}", said(&app));
        let _ = app.update(Message::GeneralNote(view.clone(), 0, "Props stay 14 days".into()));
        let _ = app.update(Message::GeneralNote(view.clone(), 1, "Joints filled with C20/25".into()));
        assert!(said(&app).iter().any(|t| t == "Joints filled with C20/25"));
        // an emptied line goes, the other moves up
        let _ = app.update(Message::GeneralNote(view.clone(), 0, String::new()));
        assert_eq!(app.document.view_presentation(&view)["schedule"]["lines"], serde_json::json!(["Joints filled with C20/25"]));
        app.keep_model_history();
        let _ = app.update(Message::GeneralNote(view.clone(), 1, "Another".into()));
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.view_presentation(&view)["schedule"]["lines"].as_array().unwrap().len(), 1, "a line is one step");
        // a second sheet has the same ones
        let _ = app.update(Message::NewSheet("Second sheet"));
        let second = Arc::<str>::from(app.active_doc_sheet.as_deref().unwrap());
        let _ = app.update(Message::PlaceGeneralNotes(second.clone(), "General notes"));
        assert_eq!(app.document.sheet(&second).unwrap().views[0].plan, *view);
    }

    #[test]
    #[ignore = "requires a local IFCX fixture with a placed pile legend and a new output directory"]
    fn an_imported_pile_legend_reopens_and_exports_on_its_sheet() {
        let input = PathBuf::from(std::env::var_os("PILE_LEGEND_IFCX").unwrap());
        let output = PathBuf::from(std::env::var_os("PILE_LEGEND_OUTPUT").unwrap());
        std::fs::create_dir(&output).unwrap();
        let open = |path: &std::path::Path| {
            let mut app = App::default();
            app.set_model(Arc::new(crate::loaders::load(path).unwrap()));
            app
        };
        let inspect = |app: &mut App| {
            let plan = app.document.plans().iter().find(|p| p.drawing.as_deref() == Some("pile-schedule")).unwrap();
            let path = plan.path.clone();
            let tags: Vec<_> = plan.tags.iter().map(|n| n.text.clone()).collect();
            assert!(!tags.is_empty());
            assert!(!tags.iter().any(|t| matches!(t.as_str(), "X (m)" | "Y (m)")));
            let sheet = app.document.sheets().iter().find(|s| s.views.iter().any(|v| v.plan == path)).unwrap();
            let sheet_path = sheet.path.clone();
            app.open_doc_sheet(&sheet_path);
            let drawing = app.drawing_to_export().unwrap();
            assert!(tags.iter().all(|tag| drawing.texts.iter().any(|t| &t.text == tag)));
            tags
        };
        let mut current = open(&input);
        let tags = inspect(&mut current);
        current.export_shown_to(&output.join("legend.pdf")).unwrap();
        let saved = output.join("roundtrip.ifcx");
        let bytes = crate::export::to_bytes(current.model.as_ref().unwrap(), &current.document_now(), "roundtrip.ifcx").unwrap();
        std::fs::write(&saved, bytes).unwrap();
        assert_eq!(inspect(&mut open(&saved)), tags);
    }

    #[test]
    #[ignore = "requires a structural sheet IFCX fixture with a plan, axon and linked section"]
    fn linked_section_on_structural_sheet_exports_without_unrelated_section_marks() {
        let input = PathBuf::from(std::env::var_os("STRUCTURAL_SHEET_IFCX").unwrap());
        let mut app = App::default();
        app.set_model(Arc::new(crate::loaders::load(&input).unwrap()));
        let sheet = app.document.sheets().iter().find(|s| s.number == "CP-21").unwrap();
        assert!(sheet.views.len() >= 4);
        for placement in &sheet.views {
            let name = app.document.view_name(&placement.plan).unwrap_or_default();
            if name.starts_with("P1 ·") || name.starts_with("P2 ·") {
                assert_eq!(Some(placement.scale), app.document.view_scale(&placement.plan));
                assert!(app.document.view_notes(&placement.plan).unwrap().iter().any(|n| n.text.contains("constructief te bepalen")));
            }
        }
        let plan = &sheet.views[0].plan;
        let sections = crate::drawing2d::plan_sections(&app.document, plan);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].0, "A");
        assert!(crate::drawing2d::plan_sections(&app.document, &sheet.views[1].plan).is_empty());
        assert_eq!(app.document.plan(plan).unwrap().dimensions.len(), 4);
        let path = sheet.path.clone();
        app.open_doc_sheet(&path);
        let drawing = app.drawing_to_export().unwrap();
        for pitch in ["Ø12-200", "Ø12-150"] {
            assert!(drawing.texts.iter().any(|n| n.text.contains(pitch)));
        }
        let path = PathBuf::from(std::env::var_os("STRUCTURAL_SHEET_PDF").unwrap());
        app.export_shown_to(&path).unwrap();
    }

    #[test]
    fn a_picked_sheet_dimension_accepts_and_removes_an_individual_reference() {
        let (mut app, sheet, view, _) = sheet_with_plan(false);
        let _ = app.update(Message::AddDimension(view.clone(), [0., 0.], [8., 0.]));
        app.pick_on_sheet(Some(SheetPick::Dimension(0, 0)));
        let _ = app.update(Message::ArmDimensionReference(Some((view.clone(), 0))));
        let paper = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(paper.reference_pick, Some((0, 0)));
        let _ = app.update(Message::InsertDimensionReference(view.clone(), 0, [3., 0.]));
        let points = |app: &App| app.document.view_marks(&view).unwrap().0[0].references()
            .map(|(at, _)| at).collect::<Vec<_>>();
        assert_eq!(points(&app), [[0., 0.], [3., 0.], [8., 0.]]);
        // the witness lines stay in edit until Esc: the next click takes one away again
        assert!(app.reference_target.is_some());
        let _ = app.update(Message::RemoveDimensionReference(view.clone(), 0, 1));
        assert_eq!(points(&app), [[0., 0.], [8., 0.]]);
        assert_eq!(app.active_doc_sheet.as_deref(), Some(sheet.as_ref()));
    }

    #[test]
    fn a_remote_crop_keeps_its_paper_position_when_scaled_and_dragged() {
        let (mut app, sheet, plan, _) = sheet_with_plan(false);
        let mut nodes = app.document.ifcx_drawing_nodes();
        let view = nodes.iter_mut().find(|n| n["path"] == &*plan).unwrap();
        view["attributes"]["o3v::view::plan"]["presentation"]["origin"] = serde_json::json!([0.0, 0.0]);
        view["attributes"]["o3v::view::plan"]["crop"] = serde_json::json!([[1000.0, 1000.0], [1010.0, 1008.0]]);
        let nodes = nodes.into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
        app.document = crate::document::Document::from_model(&room());
        app.document.adopt_ifcx(&nodes);
        app.drop_on_sheet(&plan, [0.2, 0.14]);
        let centre = |app: &App| {
            let d = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            let (lo, hi, _) = d.frame(1);
            [(lo[0]+hi[0])/2.0, (lo[1]+hi[1])/2.0]
        };
        let _ = app.update(Message::SetScale(sheet.clone(), 1, 200.0));
        let at = centre(&app);
        assert!((at[0]-0.2).abs() < 1e-9 && (at[1]-0.14).abs() < 1e-9);
        let old = app.document.sheet(&sheet).unwrap().views[1].at;
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 1, [old[0]+0.03, old[1]-0.01]));
        let at = centre(&app);
        assert!((at[0]-0.23).abs() < 1e-9 && (at[1]-0.13).abs() < 1e-9);
        let nodes = app.document.ifcx_drawing_nodes();
        let v = nodes.iter().find(|n| n["path"] == &*plan).unwrap();
        assert_eq!(v["attributes"]["o3v::view::plan"]["presentation"]["origin"], serde_json::json!([0.0,0.0]));
    }

    #[test]
    fn the_office_stamp_keeps_its_physical_size_on_a_landscape_a1_at_one_to_one_hundred() {
        let (mut app, path, _, _) = sheet_with_plan(false);
        app.house.key = "3bm".into();
        app.scale_placed_view(&path, 0, 100.0);
        let stamp = |app: &App| crate::title_block::title_block(&app.document, app.document.sheet(&path).unwrap(), &app.house);
        let _ = app.update(Message::SetPaper(path.clone(), [1.189, 0.841]));
        let a0 = stamp(&app);
        let _ = app.update(Message::SetPaper(path.clone(), [0.841, 0.594]));
        let a1 = stamp(&app);
        assert!(a1.texts.iter().any(|t| t.text == "A1"));
        assert!(a1.texts.iter().any(|t| t.text == "1:100"));
        for (small, large) in a1.polygons.iter().zip(&a0.polygons) {
            for (p,q) in small.points.iter().zip(&large.points) {
                assert!((p[0] + 0.348 - q[0]).abs()<1e-9 && (p[1]-q[1]).abs()<1e-9);
            }
        }
        for name in ["Sheet", "Tekeningnr:", "Opdrachtgever:"] {
            let positions = [&a1,&a0].map(|s| s.texts.iter().find(|t| t.text == name).unwrap());
            assert_eq!(positions[0].height, positions[1].height);
            assert!((positions[0].at[0]+0.348-positions[1].at[0]).abs()<1e-9);
            assert_eq!(positions[0].at[1],positions[1].at[1]);
        }
    }

    #[test]
    fn office_frame_and_revision_entries_reopen_at_their_paper_coordinates() {
        let (mut app, path, _, _) = sheet_with_plan(false);
        let _ = app.update(Message::ProjectAddress("Projectadres".into()));
        let _ = app.update(Message::SheetRevision(path.clone(), 0, true, "20-11-2026".into()));
        let _ = app.update(Message::SheetRevision(path.clone(), 0, false, "Paalnummers gewijzigd".into()));
        let nodes = app.document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
        let mut doc = crate::document::Document::from_model(&room());
        doc.adopt_ifcx(&nodes);
        let sheet = doc.sheet(&path).unwrap();
        let mut style = app.house.clone();
        style.key = "3bm".into();
        let block = crate::title_block::title_block(&doc,sheet,&style);
        assert!(block.owns_frame);
        let text_at = |value: &str| block.texts.iter().find(|t| t.text == value).unwrap().at;
        for (value, dx, y) in [("Projectadres",-0.19065,0.06626), ("A.",-0.20622,0.09224),
                ("20-11-2026",-0.2085,0.09224), ("Paalnummers gewijzigd",-0.2085,0.08754)] {
            let p = text_at(value);
            assert!((p[0]-sheet.paper[0]-dx).abs()<1e-8 && (p[1]-y).abs()<1e-8, "{value}: {p:?}");
        }
        // a long street makes the whole address smaller, so it stays clear of the paper's edge
        let mut long = style.clone();
        long.company = bim_library::house::Company { name: "Bureau".into(), address: "Burgemeester van der Langestraatnaamsingel 131".into(), postcode: "1234 AB".into(), city: "Plaats".into(), ..Default::default() };
        let addressed = crate::title_block::title_block(&doc, sheet, &long);
        let height = |value: &str| addressed.texts.iter().find(|t| t.text == value).unwrap().height;
        assert!(height("Bureau") < 0.0025);
        assert!(["Burgemeester van der Langestraatnaamsingel 131", "1234 AB Plaats"].iter().all(|v| (height(v) - height("Bureau")).abs() < 1e-12));
        // the client yet to be filled in says so in capitals; a client given stands there instead
        assert!(block.texts.iter().any(|t| t.text == "OPDRACHTGEVER"));
        assert_eq!(block.fields.iter().find(|(f, _, _)| *f == bim_library::house::Field::Client).map(|(_, _, v)| v.as_str()), Some(""));
        let mut given = doc.clone();
        given.set_title_value(&path, bim_library::house::Field::Client, "Gemeente".into());
        let filled = crate::title_block::title_block(&given, given.sheet(&path).unwrap(), &style);
        assert!(filled.texts.iter().any(|t| t.text == "Gemeente") && !filled.texts.iter().any(|t| t.text == "OPDRACHTGEVER"));
        // no letters for the revisions that are not there
        assert!(!block.texts.iter().any(|t| t.text == "B." || t.text == "F."));
        // the office with where it is, and that this is no sheet to build from
        style.company = bim_library::house::Company { name: "Bureau".into(), address: "Straat 1".into(), postcode: "1234 AB".into(), city: "Plaats".into(), phone: "010 1234567".into(), slogan: "Wij tekenen".into(), ..Default::default() };
        let block = crate::title_block::title_block(&doc, sheet, &style);
        for (value, bold) in [("Bureau", true), ("Straat 1", false), ("1234 AB Plaats", false), ("T. 010 1234567", false), ("Wij tekenen", false), ("Tekening ongeschikt voor uitvoeringsfase", true)] {
            assert_eq!(block.texts.iter().find(|t| t.text == value).map(|t| t.bold), Some(bold), "{value}");
        }
    }

    #[test]
    fn a_title_block_takes_a_logo_that_is_an_svg() {
        let (mut app, _, _, _) = sheet_with_plan(false);
        app.house.key = "3bm".into();
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="20" height="20" fill="#ff0000"/><image href="elsewhere.png" width="9" height="9"/></svg>"##;
        let uri = crate::raster::data_uri(svg).unwrap();
        assert!(uri.starts_with("data:image/svg+xml;base64,"));
        assert!(crate::raster::data_uri(b"<svg").is_err());
        app.house.logo = Some(uri);
        let logo = app.paper_drawing(app.theme.palette(), Language::English).unwrap().block.logo.expect("the logo");
        assert_eq!(logo.pixels, [2048, 1024]);
        let pixels = image::load_from_memory(&logo.bytes).unwrap().to_rgba8();
        assert_eq!((pixels.get_pixel(512, 512).0, pixels.get_pixel(1536, 512).0[3]), ([255, 0, 0, 255], 0), "red on the left, open on the right");
        let [lo, hi] = logo.bounds;
        assert!(((hi[0] - lo[0]) / (hi[1] - lo[1]) - 2.0).abs() < 1e-6, "in its own proportions");
    }

    #[test]
    fn branded_stamp_exports_vector_titles_house_colours_and_the_embedded_logo() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let (mut app, _, _, _) = sheet_with_plan(false);
        app.house.key = "3bm".into();
        app.house.logo = Some(format!("data:image/png;base64,{}", STANDARD.encode(include_bytes!("../../../assets/icons/128x128.png"))));
        let drawing = app.drawing_to_export().unwrap();
        let block = app.paper_drawing(app.theme.palette(), Language::English).unwrap().block;
        assert_eq!(drawing.images.first(), block.logo.as_ref());
        assert!(block.logo.is_some());
        assert_eq!(drawing.polygons, block.polygons);
        let header = drawing.texts.iter().find(|t| t.text == "Sheet").unwrap();
        assert_eq!(header.color, Some([255,255,255]));
        let pdf = crate::export::pdf::pdf(&drawing);
        let pdf = String::from_utf8_lossy(&pdf);
        assert!(pdf.contains("/Subtype /Image") && pdf.contains("(Sheet) Tj"));
    }

    #[test]
    fn edited_title_fields_survive_reopening_and_match_the_export() {
        use bim_library::house::Field;
        let (mut app, sheet, _, _) = sheet_with_plan(false);
        app.scale_placed_view(&sheet, 0, 100.0);
        let second = app.document.add_sheet("Details");
        for (field, value) in [(Field::ProjectNumber, "42"), (Field::Title, "Fundering"), (Field::Number, "CP-21"), (Field::Revision, "B")] {
            let _ = app.update(Message::SheetField(sheet.clone(), field, value.into()));
        }
        let nodes = app.document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
        let mut reopened = crate::document::Document::from_model(&room());
        reopened.adopt_ifcx(&nodes);
        assert_eq!(reopened.title_value(reopened.sheet(&second).unwrap(), Field::ProjectNumber), "42");
        assert_eq!(reopened.title_value(reopened.sheet(&second).unwrap(), Field::Revision), "");
        assert_eq!(reopened.sheet(&sheet).unwrap().title, "CP-21 Fundering");
        app.document = reopened;
        let drawing = app.drawing_to_export().unwrap();
        let pdf = crate::export::pdf::pdf(&drawing);
        for value in ["42", "Fundering", "CP-21", "B", "1:100"] {
            assert!(drawing.texts.iter().any(|t| t.text == value), "missing {value}: {:?}", drawing.texts.iter().map(|t| &t.text).collect::<Vec<_>>());
            assert!(String::from_utf8_lossy(&pdf).contains(&format!("({value}) Tj")));
        }
    }

    #[test]
    fn supplied_sheet_frame_is_used_in_exports_and_survives_ifcx_serialization() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let (mut app, key, _, _) = sheet_with_plan(false);
        app.house.key = "3bm".into();
        let bytes = include_bytes!("../../../assets/icons/128x128.png");
        let presentation = serde_json::json!({"image": STANDARD.encode(bytes)});
        let mut nodes = app.document.ifcx_drawing_nodes();
        let source = nodes.iter_mut().find(|n| n["path"].as_str() == Some(key.as_ref())).unwrap();
        source["attributes"]["o3v::sheet"]["presentation"] = presentation.clone();
        let attrs = nodes.iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
        app.document = crate::document::Document::from_model(app.model.as_ref().unwrap());
        app.document.adopt_ifcx(&attrs);
        let drawing = app.drawing_to_export().unwrap();
        assert!(drawing.images.iter().any(|i| i.bytes.as_ref() == bytes));
        assert!(!drawing.texts.iter().any(|t| t.text == "Opdrachtgever:"));
        let nodes = app.document.ifcx_drawing_nodes();
        let saved = nodes.iter().find(|n| n["path"].as_str() == Some(key.as_ref())).unwrap();
        assert_eq!(saved["attributes"]["o3v::sheet"]["presentation"], presentation);
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        let picked = press_at(&drawing, &mut state, fit.point([0.005,0.005])).unwrap();
        assert!(matches!(picked, Message::PickOnSheet(Some(SheetPick::Paper))));
        let _ = app.update(picked);
        use bim_library::house::Field;
        let fields = [(Field::ProjectNumber,"3345"),(Field::Project,"Testproject"),(Field::Client,"Opdrachtgever"),
                      (Field::Phase,"UO"),(Field::Status,"CONCEPT"),(Field::Date,"20-11-2026"),(Field::Number,"CP-21")];
        for (f, value) in fields {
            let _ = app.update(Message::SheetField(key.clone(),f,value.into()));
        }
        let _ = app.update(Message::ProjectAddress("Projectadres".into()));
        let nodes = app.document.ifcx_drawing_nodes();
        let attrs = nodes.into_iter().map(|n| (n["path"].as_str().unwrap().to_owned(), n["attributes"].clone())).collect::<Vec<_>>();
        let mut restored = crate::document::Document::from_model(app.model.as_ref().unwrap());
        restored.adopt_ifcx(&attrs);
        let sheet = restored.sheet(&key).unwrap();
        assert_eq!(restored.project_address, "Projectadres");
        for (f,value) in fields { assert_eq!(restored.title_value(sheet,f),value); }
        let block = crate::title_block::title_block(&restored,sheet,&app.house);
        assert!(block.logo.is_some());
        assert!(block.texts.iter().any(|t| t.text == "Projectadres"));
        assert!(block.texts.iter().any(|t| t.text == "CONCEPT"));
    }

    #[test]
    fn the_date_and_status_of_a_sheet_go_on_every_sheet_in_one_step() {
        use bim_library::house::Field;
        let (mut app, first, _, _) = sheet_with_plan(false);
        let _ = app.update(Message::NewSheet("Sheet"));
        let others: Vec<String> = app.document.sheets().iter().map(|s| s.path.clone()).filter(|p| p.as_str() != first.as_ref()).collect();
        assert!(!others.is_empty());
        let said = |app: &App, path: &str, field| app.document.title_value(app.document.sheet(path).unwrap(), field).to_string();
        let _ = app.update(Message::SheetField(first.clone(), Field::Status, "CONCEPT".into()));
        let _ = app.update(Message::SheetField(first.clone(), Field::Date, "20-11-2026".into()));
        let number = said(&app, &others[0], Field::Number);
        let _ = app.update(Message::SheetFieldsEverywhere(first.clone()));
        for other in &others {
            assert_eq!((said(&app, other, Field::Status).as_str(), said(&app, other, Field::Date).as_str()), ("CONCEPT", "20-11-2026"));
        }
        assert_eq!(said(&app, &others[0], Field::Number), number, "its own number stays");
        app.undo_step();
        assert_eq!(said(&app, &others[0], Field::Status), "");
        assert_eq!(said(&app, &first, Field::Status), "CONCEPT");
    }

    #[test]
    fn sheet_wheel_keeps_cursor_anchor_and_panned_click_picks_the_same_view() {
        let (mut app, _, _, drawing) = sheet_with_plan(false);
        let mut state = PaperState::default();
        let base = Fit::of(drawing.sheet.paper, bounds().size());
        let target = base.point([0.21, 0.1485]);
        let at = Point::new(target.x - 31., target.y + 23.);
        let send = |d: &PaperDrawing, state: &mut PaperState, event, at| {
            canvas::Program::update(d, state, &event, bounds(), mouse::Cursor::Available(at)).unwrap().into_inner().0
        };
        let wheel = iced::Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0., y: 3. } });
        let nav = send(&drawing, &mut state, wheel, at).unwrap();
        let _ = app.update(nav);
        let zoomed = base.navigated(bounds().size(), app.sheet_zoom, app.sheet_pan);
        assert!(zoomed.point(base.paper(at)).distance(at) < 0.001);
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        send(&drawing, &mut state, iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)), at);
        let end = Point::new(at.x+47., at.y-21.);
        let nav = send(&drawing, &mut state, iced::Event::Mouse(mouse::Event::CursorMoved { position: end }), end).unwrap();
        let _ = app.update(nav);
        send(&drawing, &mut state, iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)), end);
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let shown = base.navigated(bounds().size(), app.sheet_zoom, app.sheet_pan);
        let click = shown.point(base.paper(target));
        assert!(matches!(press_at(&drawing, &mut state, click), Some(Message::PickOnSheet(Some(SheetPick::View(0))))));
        let _ = app.update(Message::Fit);
        assert_eq!((app.sheet_zoom, app.sheet_pan), (1., [0.;2]));
    }

    #[test]
    fn a_picked_view_is_scaled_cut_again_and_taken_off() {
        let (mut app, sheet, plan, drawing) = sheet_with_plan(false);
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        let message = press_at(&drawing, &mut state, fit.point([0.21, 0.1485])).expect("a pick");
        assert!(matches!(message, Message::PickOnSheet(Some(SheetPick::View(0)))), "{message:?}");
        let _ = app.update(message);
        assert_eq!(app.cut_edit, Some((plan.to_string(), "1.200".to_string())));
        let _ = app.update(Message::SetScale(sheet.clone(), 0, 50.0));
        assert_eq!(app.document.sheet(&sheet).unwrap().views[0].scale, 50.0);
        // a scale of the view's own, which its kind does not offer, can be chosen on the sheet too
        let offers = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.sheet_properties(app.theme.palette(), Language::English).unwrap()).find("1:33").is_ok();
        assert!(!offers(&app));
        assert!(app.document.set_view_scale(&plan, 33.0));
        assert!(offers(&app));
        // the cut height: the plan is cut again, and the floor plan's section box follows
        let _ = app.update(Message::CutText("2,5".into()));
        let _ = app.update(Message::ApplyCut);
        assert_eq!(app.document.plan(&plan).unwrap().cut, 2.5);
        assert!(app.cuts.contains_key(&*plan));
        assert_eq!(app.active_plan.as_deref(), Some(&*plan));
        assert!((app.section.unwrap().max.z - 2.5).abs() < 1e-6);
        // the paper
        let _ = app.update(Message::PickOnSheet(None));
        let _ = app.update(Message::SetPaper(sheet.clone(), PAPERS[3].1));
        assert_eq!(app.document.sheet(&sheet).unwrap().paper, [0.841, 0.594]);
        // taken off with Delete
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(0))));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let delete = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Delete),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Delete),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        });
        assert!(canvas::Program::update(&drawing, &mut PaperState::default(), &delete, bounds(), mouse::Cursor::Unavailable).is_none(), "the app takes Delete");
        let _ = app.update(Message::DeletePicked);
        assert!(app.document.sheet(&sheet).unwrap().views.is_empty());
        assert_eq!(app.sheet_pick, None);
    }

    #[test]
    fn dragging_a_side_of_a_picked_view_crops_its_floor_plan() {
        let (mut app, _, plan, _) = sheet_with_plan(false);
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(0))));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        // the right handle, dragged to x = 5 m of the 8 m room
        let (side, at) = drawing.handles(0)[1];
        assert_eq!(side, Side::Right);
        let mut state = PaperState::default();
        assert!(press_at(&drawing, &mut state, fit.point(at)).is_none());
        assert_eq!(state.crop, Some((0, Side::Right)));
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let to = fit.point(drawing.to_paper(0, [5.0, 2.5]));
        let action = canvas::Program::update(&drawing, &mut state, &moved, bounds(), mouse::Cursor::Available(to)).expect("a crop");
        let message = action.into_inner().0.expect("a message");
        let Message::CropPlan(_, Some((lo, hi))) = &message else { panic!("{message:?}") };
        assert!((hi[0] - 5.0).abs() < 0.01 && hi[0] > lo[0], "{lo:?} {hi:?}");
        let _ = app.update(message);
        let crop = app.document.plan(&plan).unwrap().crop.expect("cropped");
        assert!((crop.1[0] - 5.0).abs() < 0.01);
        // what is drawn stays where it was; the frame is the crop
        let cropped = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(cropped.to_paper(0, [0.0, 0.0]), drawing.to_paper(0, [0.0, 0.0]));
        let (lo, hi, _) = cropped.frame(0);
        assert!((hi[0] - cropped.to_paper(0, [5.0, 0.0])[0]).abs() < 1e-6 && lo[0] < hi[0]);
        // the floor plan's tab shows the crop too
        assert!((app.section.unwrap().max.x - 5.0).abs() < 0.01);
        assert_eq!(clip([0.0, 0.0], [10.0, 0.0], [1.0, -1.0], [5.0, 1.0]), Some(([1.0, 0.0], [5.0, 0.0])));
        assert_eq!(clip([0.0, 2.0], [10.0, 2.0], [1.0, -1.0], [5.0, 1.0]), None);
        // shown whole again
        let _ = app.update(Message::CropPlan(plan.clone(), None));
        assert_eq!(app.document.plan(&plan).unwrap().crop, None);
    }

    #[test]
    fn two_clicks_with_the_section_tool_draw_a_section_that_opens_and_can_be_placed() {
        let (mut app, sheet, _, _) = sheet_with_plan(false);
        let _ = app.update(Message::SectionTool(true));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        // across the room at y = 2.5, from west to east: it looks north
        assert!(press_at(&drawing, &mut state, fit.point(drawing.to_paper(0, [1.0, 2.5]))).is_none());
        let message = press_at(&drawing, &mut state, fit.point(drawing.to_paper(0, [7.0, 2.5]))).expect("a section");
        assert!(matches!(message, Message::NewSection(..)), "{message:?}");
        let _ = app.update(message);
        assert!(!app.section_tool);
        let section = app.document.sections()[0].clone();
        assert_eq!(section.name, "Section A");
        assert!((section.from[0] - 1.0).abs() < 1e-6 && (section.to[0] - 7.0).abs() < 1e-6);
        // it opens like a floor plan, level, in its box
        assert_eq!(app.active_plan.as_deref(), Some(section.path.as_str()));
        assert!(app.section_on);
        // placed on the sheet: a cut through both long walls at u = 0 and 6 m
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), Arc::from(section.path.as_str())));
        let cut = app.cuts.get(&section.path).expect("drawn");
        let (lo, hi) = cut.extent.expect("something cut");
        assert!((lo[0] + 1.0).abs() < 1e-4 && (hi[0] - 7.0).abs() < 1e-4 && (hi[1] - 3.0).abs() < 1e-4, "{lo:?} {hi:?}");
        // and the floor plan on the sheet shows where it is
        let _ = app.update(Message::OpenDocSheet(sheet.clone()));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(drawing.placed[0].sections.len(), 1);
        // the four elevations at once
        let _ = app.update(Message::MakeElevations(["North", "East", "South", "West"]));
        let names: Vec<&str> = app.document.sections().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Section A", "North", "East", "South", "West"]);
        let north = &app.document.sections()[1];
        assert_eq!(north.axes().1, [0.0, -1.0], "the north elevation looks south");
        let _ = app.update(Message::RemoveSection(Arc::from(north.path.clone().as_str())));
        assert_eq!(app.document.sections().len(), 4);
    }

    #[test]
    fn a_view_dragged_from_the_views_list_is_placed_on_the_sheet_where_it_is_let_go() {
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        // pressed on the plan in the Views list: the sheet carries it, its frame at 1:100
        let _ = app.update(Message::GrabView(plan.clone()));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let carried = drawing.carrying.as_ref().expect("carried");
        assert_eq!((&*carried.0, carried.1.as_str()), (&*plan, "00"));
        assert_eq!(carried.2, Some(([0.0, 0.0], [8.0, 5.0])), "cut while it is carried");
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let _ = canvas::Program::update(&drawing, &mut state, &moved, bounds(), mouse::Cursor::Available(fit.point([0.1, 0.08])));
        assert!(state.carry.is_some(), "drawn under the pointer");
        let release = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let action = canvas::Program::update(&drawing, &mut state, &release, bounds(), mouse::Cursor::Available(fit.point([0.1, 0.08]))).expect("a drop");
        let message = action.into_inner().0.expect("a message");
        assert!(matches!(&message, Message::DropOnSheet(v, at) if *v == plan && (at[0] - 0.1).abs() < 1e-6 && (at[1] - 0.08).abs() < 1e-6), "{message:?}");
        // the release also lets go of the view, before or after the drop
        let _ = app.update(Message::LetGoView);
        let _ = app.update(message);
        let placed = &app.document.sheet(&sheet).unwrap().views;
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].plan, *plan);
        assert!((placed[0].at[0] - 0.1).abs() < 1e-6 && (placed[0].at[1] - 0.08).abs() < 1e-6);
        assert_eq!(app.sheet_pick, Some(SheetPick::View(0)), "picked, to scale or crop it");
        assert_eq!(app.dragging_view, None);
        // let go elsewhere: nothing more is placed
        let _ = app.update(Message::GrabView(plan.clone()));
        let _ = app.update(Message::LetGoView);
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert!(drawing.carrying.is_none());
        let action = canvas::Program::update(&drawing, &mut PaperState::default(), &release, bounds(), mouse::Cursor::Available(fit.point([0.3, 0.2])));
        assert!(!matches!(action.and_then(|a| a.into_inner().0), Some(Message::DropOnSheet(..))));
        // pressed and let go on the plan in the list (a click): it opens, nothing is carried
        let _ = app.update(Message::GrabView(plan.clone()));
        let _ = app.update(Message::ReleaseView(plan.clone()));
        assert_eq!((app.active_plan.as_deref(), app.dragging_view.as_ref()), (Some(&*plan), None));
    }

    #[test]
    fn the_text_tool_puts_a_text_on_a_placed_view_which_a_click_picks() {
        let (mut app, _, plan, _) = sheet_with_plan(false);
        let _ = app.update(Message::NoteTool(true));
        let _ = app.update(Message::NoteText("Living".into()));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let placed = press_at(&drawing, &mut PaperState::default(), fit.point(drawing.to_paper(0, [3.0, 2.0]))).expect("a text");
        let Message::AddNote(v, at, wording) = &placed else { panic!("{placed:?}") };
        assert!(*v == plan && (at[0] - 3.0).abs() < 1e-3 && (at[1] - 2.0).abs() < 1e-3 && wording == "Living", "{placed:?}");
        let _ = app.update(placed);
        // the view's own: its tab has it too
        assert_eq!(app.document.view_notes(&plan).unwrap().len(), 1);
        let _ = app.update(Message::NoteTool(false));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(drawing.placed[0].notes.len(), 1);
        let on_it = fit.point(drawing.to_paper(0, [3.0, 2.0])) + Vector::new(4.0, -3.0);
        let pick = press_at(&drawing, &mut PaperState::default(), on_it).expect("a pick");
        assert!(matches!(pick, Message::PickOnSheet(Some(SheetPick::Note(0, 0)))), "{pick:?}");
        let _ = app.update(pick);
        assert_eq!(app.note_text, "Living");
        let _ = app.update(Message::NoteText("Living room".into()));
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].text, "Living room");
        let _ = app.update(Message::DeletePicked);
        assert!(app.document.view_notes(&plan).unwrap().is_empty());
    }

    #[test]
    fn a_click_on_a_dimension_picks_it_for_removal() {
        let (mut app, _, plan, _) = sheet_with_plan(false);
        let _ = app.update(Message::AddDimension(plan.clone(), [0.0, 0.0], [8.0, 0.0]));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let (a, b) = drawing.dimension_line(0, 0).expect("a dimension line");
        let on_line = fit.point([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]) + Vector::new(0.0, 2.0);
        let message = press_at(&drawing, &mut PaperState::default(), on_line).expect("a pick");
        assert!(matches!(message, Message::PickOnSheet(Some(SheetPick::Dimension(0, 0)))), "{message:?}");
        let _ = app.update(message);
        let _ = app.update(Message::RemovePicked);
        assert!(app.document.plan(&plan).unwrap().dimensions.is_empty());
    }

    /// The canvas at 2 pixels per paper millimetre.
    fn bounds() -> Rectangle {
        Rectangle::new(Point::ORIGIN, Size::new(420.0 * 2.0 + 2.0 * MARGIN, 297.0 * 2.0 + 2.0 * MARGIN))
    }

    #[test]
    fn the_booklet_shows_every_sheet_and_opens_one_on_a_double_click() {
        use crate::app::DocTab;
        use bim_library::house::Field;
        let (mut app, _) = app_with_plan();
        let _ = app.update(Message::NewSheet("Plattegrond"));
        let _ = app.update(Message::NewSheet("Doorsnede"));
        let _ = app.update(Message::ShowBooklet);
        assert!(app.booklet.shown && app.doc_tabs().contains(&DocTab::Booklet));
        assert_eq!(app.doc_tabs()[app.active_doc_tab()], DocTab::Booklet);
        assert!(app.active_doc_sheet.is_none());
        // a page per sheet, each with its own title block
        let pages: Vec<PaperDrawing> = app.document.sheets().iter().filter_map(|s| app.booklet_page(&s.path, app.theme.palette(), Language::English)).collect();
        assert_eq!(pages.len(), 2);
        let title = |d: &PaperDrawing| d.block.fields.iter().find(|(f, _, _)| *f == Field::Title).map(|(_, r, v)| (*r, v.clone())).unwrap();
        assert_eq!((title(&pages[0]).1.as_str(), title(&pages[1]).1.as_str()), ("Plattegrond", "Doorsnede"));
        // the wheel scrolls the booklet, not the page
        let fit = Fit::of(pages[1].sheet.paper, bounds().size());
        let wheel = iced::Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 } });
        let middle = fit.point([0.1, 0.1]);
        assert!(canvas::Program::update(&pages[1], &mut PaperState::default(), &wheel, bounds(), mouse::Cursor::Available(middle)).is_none());
        // the title block of the second sheet is typed into there
        let ([lo, hi], _) = title(&pages[1]);
        let mut state = PaperState::default();
        let second = app.document.sheets()[1].path.clone();
        assert!(matches!(press_at(&pages[1], &mut state, fit.point([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0])), Some(Message::TypeTitle(sheet, Field::Title)) if *sheet == *second));
        // a double click elsewhere on the page opens that sheet in its tab
        let mut state = PaperState::default();
        assert!(press_at(&pages[1], &mut state, middle).is_none());
        let opened = press_at(&pages[1], &mut state, middle).expect("a double click");
        let _ = app.update(opened);
        assert!(!app.booklet.shown && app.booklet.open, "the booklet's tab stays");
        assert_eq!(app.active_doc_sheet.as_deref(), Some(app.document.sheets()[1].path.as_str()));
        // the booklet as one PDF: a drawing per sheet
        assert_eq!(app.booklet_drawings().len(), 2);
        let _ = app.update(Message::ShowBooklet);
        assert!(app.booklet.shown && app.active_doc_sheet.is_none());
        let k = app.doc_tabs().iter().position(|t| *t == DocTab::Booklet).unwrap();
        let _ = app.close_tab(k);
        assert!(!app.booklet.open && !app.doc_tabs().contains(&DocTab::Booklet));
    }

    #[test]
    fn a_field_of_the_title_block_is_typed_into_on_the_sheet() {
        use bim_library::house::Field;
        let (mut app, _) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let (_, [lo, hi], value) = drawing.block.fields.iter().find(|(f, _, _)| *f == Field::Title).expect("the title can be typed into").clone();
        assert_eq!(value, "Sheet");
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        // a click in the field starts typing there, all it says being selected
        let middle = fit.point([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
        let message = press_at(&drawing, &mut state, middle).expect("the field is typed into");
        let sheet = app.document.sheets()[0].path.clone();
        assert!(matches!(&message, Message::TypeTitle(at, Field::Title) if **at == *sheet));
        let _ = app.update(message);
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(drawing.typing, Some(Field::Title));
        // what is typed is on the sheet at once, and a press beside the field leaves it there
        let _ = app.update(Message::SheetField(sheet.as_str().into(), Field::Title, "Plan".into()));
        let beside = fit.point([0.1, 0.2]);
        let message = press_at(&drawing, &mut state, beside).expect("done typing");
        assert!(matches!(message, Message::TitleTyped(true)));
        let _ = app.update(message);
        assert!(app.title_typing.is_none());
        assert_eq!(app.document.sheets()[0].name, "Plan");
        // Escape: the field says again what it did
        let _ = app.update(Message::TypeTitle(sheet.as_str().into(), Field::Title));
        let _ = app.update(Message::SheetField(sheet.as_str().into(), Field::Title, "Other".into()));
        let _ = app.update(Message::TitleTyped(false));
        assert!(app.title_typing.is_none());
        assert_eq!(app.document.sheets()[0].name, "Plan");
        // what was typed is one step back
        let _ = app.update(Message::TypeTitle(sheet.as_str().into(), Field::Client));
        for typed in ["V", "Vd", "Vdh"] {
            let _ = app.update(Message::SheetField(sheet.as_str().into(), Field::Client, typed.into()));
        }
        let _ = app.update(Message::TitleTyped(true));
        let client = |app: &App| app.document.title_value(&app.document.sheets()[0], Field::Client).to_owned();
        assert_eq!(client(&app), "Vdh");
        let _ = app.update(Message::Undo);
        assert_eq!(client(&app), "");
        let _ = app.update(Message::Redo);
        assert_eq!(client(&app), "Vdh");
        // the project's address is taken back as its client is
        for typed in ["D", "Dordrecht"] {
            let _ = app.update(Message::ProjectAddress(typed.into()));
        }
        let _ = app.update(Message::Undo);
        assert_eq!((app.document.project_address.as_str(), client(&app).as_str()), ("", "Vdh"));
    }

    #[test]
    fn the_title_block_and_its_frame_are_picked_as_one_beside_its_fields() {
        let (mut app, _) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        // a point of the block where nothing is typed, and one on the frame's left side
        let [lo, hi] = drawing.block.bounds;
        let free = (0..400).map(|k| [lo[0] + (hi[0] - lo[0]) * f64::from(k % 20) / 20.0, lo[1] + (hi[1] - lo[1]) * f64::from(k / 20) / 20.0])
            .find(|at| !drawing.block.fields.iter().any(|(_, [a, b], _)| (a[0]..=b[0]).contains(&at[0]) && (a[1]..=b[1]).contains(&at[1]))).expect("not all of it is fields");
        for at in [free, [0.02, drawing.sheet.paper[1] / 2.0]] {
            assert!(matches!(press_at(&drawing, &mut state, fit.point(at)), Some(Message::PickOnSheet(Some(SheetPick::Block)))), "{at:?}");
            assert!(state.over.is_none(), "no selection box");
        }
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::Block)));
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(app.picked_on_sheet(), [SheetPick::Block]);
        // the pane says what it holds, and whose it is; Delete leaves it on the sheet
        assert!(crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.sheet_type_selector(app.theme.palette(), Language::English).unwrap()).find("Title block with frame").is_ok());
        app.remove_picked();
        assert_eq!(app.document.sheets().len(), 1);
        // beside it all: the paper, as before
        assert!(matches!(press_at(&drawing, &mut state, fit.point([0.1, 0.2])), Some(Message::PickOnSheet(Some(SheetPick::Paper)))));
    }

    fn press_at(drawing: &PaperDrawing, state: &mut PaperState, at: Point) -> Option<Message> {
        let press = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let action = canvas::Program::update(drawing, state, &press, bounds(), mouse::Cursor::Available(at))?;
        action.into_inner().0
    }

    #[test]
    fn a_new_sheet_opens_in_its_tab_and_takes_a_floor_plan_as_its_cut() {
        let (mut app, plan) = app_with_plan();
        let _ = app.update(Message::NewSheet("Sheet"));
        let sheet = Arc::<str>::from(app.document.sheets()[0].path.as_str());
        assert_eq!(app.doc_tabs(), [DocTab::Model, DocTab::Plan(0), DocTab::DocSheet(0)]);
        assert_eq!(app.active_doc_tab(), 2);
        assert_eq!(app.tab_title(DocTab::DocSheet(0)), "A01 Sheet");
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), plan.clone()));
        assert_eq!(app.document.sheet(&sheet).unwrap().views.len(), 1);
        // the floor plan as the walls' outline at its cut
        let cut = app.cuts.get(&*plan).expect("cut");
        assert_eq!(cut.extent, Some(([0.0, 0.0], [8.0, 5.0])));
        // moved over the paper
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [0.1, 0.1]));
        assert_eq!(app.document.sheet(&sheet).unwrap().views[0].at, [0.1, 0.1]);
        // the 3D view's tab, then the sheet's again, then closed
        let _ = app.update(Message::SelectTab(0));
        assert_eq!(app.active_doc_sheet, None);
        let _ = app.update(Message::SelectTab(2));
        assert_eq!(app.active_doc_sheet.as_deref(), Some(&*sheet));
        let _ = app.update(Message::CloseTab(2));
        assert_eq!(app.doc_tabs(), [DocTab::Model, DocTab::Plan(0)]);
        assert_eq!(app.document.sheets().len(), 1, "the sheet stays in the document");
    }

    #[test]
    fn arranging_a_sheet_gives_its_views_one_scale_side_by_side_on_the_paper() {
        let (mut app, sheet, plan, _) = sheet_with_plan(false);
        let level = Arc::<str>::from(app.document.levels()[1].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let second = Arc::<str>::from(app.document.plans()[1].path.as_str());
        let _ = app.update(Message::OpenDocSheet(sheet.clone()));
        let frames = |app: &App| {
            let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            let ((lo0, hi0, _), (lo1, hi1, _)) = (drawing.frame(0), drawing.frame(1));
            ((lo0, hi0), (lo1, hi1))
        };
        // the one in the middle leaves no room for another at 1:50: that goes to a corner
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), second.clone()));
        let (first, next) = frames(&app);
        assert!((0..2).all(|k| (first.0[k] - next.0[k]).abs() > 0.03), "{first:?} {next:?}");
        // beside one at the left there is room
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.sheet(&sheet).unwrap().views.len(), 1);
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [0.11, 0.15]));
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), second.clone()));
        let (first, next) = frames(&app);
        assert!(!crate::sheet_layout::overlap(first, next), "{first:?} {next:?}");
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [0.21, 0.15]));
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 1, [0.21, 0.15]));
        let _ = app.update(Message::SetScale(sheet.clone(), 0, 200.0));
        // both in the middle, on top of each other; arranged they stand side by side at 1:50
        let _ = app.update(Message::ArrangeSheet(sheet.clone()));
        let views = app.document.sheet(&sheet).unwrap().views.clone();
        assert_eq!(views.iter().map(|v| (v.plan.as_str(), v.scale)).collect::<Vec<_>>(), [(&*plan, 50.0), (&*second, 50.0)]);
        assert!((views[0].at[1] - views[1].at[1]).abs() < 1e-9 && views[0].at[0] < views[1].at[0], "{views:?}");
        // their frames do not overlap and stay inside the paper's frame
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let ((lo0, hi0, _), (lo1, hi1, _)) = (drawing.frame(0), drawing.frame(1));
        assert!(hi0[0] < lo1[0], "{hi0:?} {lo1:?}");
        assert!(lo0[0] >= 0.02 && hi1[0] <= 0.41 && lo0[1] >= 0.01 && hi0[1] <= 0.287, "{lo0:?} {hi1:?}");
        // the bar offers it while nothing is picked
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1600.0, 900.0));
        assert!(ui.find("Arrange").is_ok());
    }

    #[test]
    fn the_views_on_no_sheet_fill_new_sheets() {
        let (mut app, sheet, _, _) = sheet_with_plan(false);
        let level = Arc::<str>::from(app.document.levels()[1].path.as_str());
        let _ = app.update(Message::NewPlan(level));
        let _ = app.update(Message::MakeElevations(["N", "E", "S", "W"]));
        // the second floor plan and the four elevations are on no sheet yet
        let _ = app.update(Message::FillSheets(["Floor plans", "Sections and elevations"]));
        let sheets = app.document.sheets();
        assert_eq!(sheets[0].path, *sheet);
        assert_eq!(sheets[1].name, "Floor plans");
        assert_eq!(sheets[1].views.len(), 1);
        assert!(sheets[2..].iter().all(|s| s.name == "Sections and elevations"));
        assert_eq!(sheets[2..].iter().map(|s| s.views.len()).sum::<usize>(), 4);
        // every view is on a sheet now, at one scale per kind; the first new sheet shows
        let placed: std::collections::HashSet<&str> = sheets.iter().flat_map(|s| s.views.iter().map(|v| v.plan.as_str())).collect();
        assert!(app.document.plans().iter().map(|p| p.path.as_str()).chain(app.document.sections().iter().map(|s| s.path.as_str())).all(|v| placed.contains(v)));
        assert_eq!(app.active_doc_sheet.as_deref(), Some(sheets[1].path.as_str()));
        // nothing left: no new sheet
        let count = app.document.sheets().len();
        let _ = app.update(Message::FillSheets(["Floor plans", "Sections and elevations"]));
        assert_eq!(app.document.sheets().len(), count);
    }

    #[test]
    fn a_title_is_picked_and_dragged_by_itself_and_goes_along_with_its_view() {
        let (mut app, sheet, _, drawing) = sheet_with_plan(false);
        let bounds = Rectangle::with_size(Size::new(1000.0, 800.0));
        let fit = Fit::of(drawing.sheet.paper, bounds.size());
        let title = drawing.title(0).expect("a title under the view");
        let on = [title.rows[0].0[0] + 0.004, title.rows[0].0[1] + 0.001];
        let screen = |p: [f64; 2]| mouse::Cursor::Available(fit.point(p));
        let mut state = PaperState::default();
        let press = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let send = |drawing: &PaperDrawing, state: &mut PaperState, event: &iced::Event, at: [f64; 2]| canvas::Program::update(drawing, state, event, bounds, screen(at)).and_then(|a| a.into_inner().0);
        let picked = send(&drawing, &mut state, &press, on).unwrap();
        assert!(matches!(picked, Message::PickOnSheet(Some(SheetPick::Title(0)))), "{picked:?}");
        let _ = app.update(picked);
        // dragged in two moves: the title goes, the view stays, and it is one step to take back
        let view_at = app.document.sheet(&sheet).unwrap().views[0].at;
        for by in [0.01, 0.03] {
            let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: fit.point(on) });
            let message = send(&drawing, &mut state, &moved, [on[0] + by, on[1] - by]).unwrap();
            assert!(matches!(message, Message::MoveTitle(..)), "{message:?}");
            let _ = app.update(message);
        }
        let offset = |app: &App| app.document.sheet(&sheet).unwrap().views[0].title_offset;
        assert!((offset(&app)[0] - 0.03).abs() < 1e-6 && (offset(&app)[1] + 0.03).abs() < 1e-6, "{:?}", offset(&app));
        assert_eq!(app.document.sheet(&sheet).unwrap().views[0].at, view_at);
        let place = |app: &App| app.paper_drawing(app.theme.palette(), Language::English).unwrap().title(0).unwrap().rows[0].0;
        let before = place(&app);
        // the view moved: the title goes along
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [view_at[0] - 0.05, view_at[1] + 0.02]));
        assert!((place(&app)[0] - before[0] + 0.05).abs() < 1e-6 && (place(&app)[1] - before[1] - 0.02).abs() < 1e-6);
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.sheet(&sheet).unwrap().views[0].at, view_at);
        let _ = app.update(Message::Undo);
        assert_eq!(offset(&app), [0.0; 2]);
        let _ = app.update(Message::Redo);
        assert!((offset(&app)[0] - 0.03).abs() < 1e-6);
        // taken away, the view stays without a title
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::Title(0))));
        let _ = app.update(Message::RemovePicked);
        assert_eq!(app.document.sheet(&sheet).unwrap().views.len(), 1);
        assert!(app.paper_drawing(app.theme.palette(), Language::English).unwrap().title(0).is_none());
    }

    #[test]
    fn caption_tracks_placement_and_schedule_opens_as_a_table() {
        let (mut app, sheet, plan, _) = sheet_with_plan(false);
        app.document.set_view_presentation(&plan,serde_json::json!({"caption":{"offset":[-0.01,-0.05]}}));
        let _ = app.update(Message::MoveOnSheet(sheet.clone(),0,[0.25,0.12]));
        let view=&app.document.sheet(&sheet).unwrap().views[0];
        let (at,note)=app.document.placed_caption(view).unwrap();
        assert!((at[0]-0.24).abs()<1e-8 && (at[1]-0.07).abs()<1e-8);
        assert!(note.text.ends_with(&format!("1:{}",view.scale)));
        app.document.set_view_presentation(&plan,serde_json::json!({"schedule":{"columns":["Size","Count"],"rows":[["250","4"]],"total":{"column":1,"value":4}}}));
        let _ = app.update(Message::OpenPlan(plan));
        let schedule=&app.schedules[app.active_schedule.unwrap()];
        assert_eq!(schedule.rows.len(),2);
        assert_eq!(schedule.rows[0].cells[1].as_deref(),Some("4"));
        assert!(schedule.rows[1].total);
    }

    #[test]
    fn drawing_move_keeps_round_shapes_together_and_takes_a_loose_dimension_whole() {
        use suite_app::app::drawings::marks::MarkPick;
        let (mut app,plan)=app_with_plan();
        let circle=crate::document::Circular { center:[1.,2.],radius:0.2,start:0.,sweep:std::f64::consts::TAU };
        let edges: Vec<_>=(0..24).map(|i| [circle.point(i as f64/24.), circle.point((i+1) as f64/24.)]).collect();
        app.document.add_view_shape(&plan,crate::document::ShapeKind::Circle,&edges);
        app.shift_mark(&plan,MarkPick::Line(12),[1.,-1.]);
        let moved=crate::document::Circular::from_edges(app.document.view_lines(&plan)).unwrap();
        assert!((moved.center[0]-2.).abs()<1e-8 && (moved.center[1]-1.).abs()<1e-8);
        app.document.add_note(&plan,[0.,1.],"A");
        app.shift_mark(&plan,MarkPick::Note(0),[0.2,0.3]);
        assert_eq!(app.document.view_notes(&plan).unwrap()[0].at,[0.2,1.3]);
        app.document.add_dimension(&plan,[0.,0.],[1.,0.]);
        app.shift_mark(&plan,MarkPick::Dimension(0),[0.,0.5]);
        let d=app.document.dimension_mut(&plan,0).unwrap();
        assert_eq!(d.measured_ends(),[[0.,0.5],[1.,0.5]]);
        assert_eq!((d.from,d.to),([0.,0.5],[1.,0.5]));
    }

    #[test]
    fn sheet_move_shortcuts_commit_once_and_escape_cancels() {
        let (_, _, _, mut drawing) = sheet_with_plan(false);
        drawing.pick = Some(SheetPick::View(0));
        drawing.picks = vec![SheetPick::View(0)];
        let fit = Fit::of(drawing.sheet.paper,bounds().size());
        let center = drawing.sheet.views[0].at;
        let start = fit.point(center);
        let end = fit.point([center[0]+0.01,center[1]-0.02]);
        let key = |key: keyboard::Key| iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key:key.clone(), modified_key:key, physical_key:keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location:keyboard::Location::Standard,modifiers:keyboard::Modifiers::empty(),text:None,repeat:false,
        });
        let send = |state: &mut PaperState, k| {
            let action=canvas::Program::update(&drawing,state,&key(k),bounds(),mouse::Cursor::Available(start)).unwrap();
            assert!(action.into_inner().0.is_none());
        };
        for shortcut in ["g","mv"] {
            let mut state=PaperState::default();
            for c in shortcut.chars() { send(&mut state,keyboard::Key::Character(c.to_string().into())); }
            if shortcut=="mv" { assert!(press_at(&drawing,&mut state,start).is_none()); }
            let Some(Message::MoveOnSheet(_,0,at))=press_at(&drawing,&mut state,end) else { panic!("move missing") };
            assert!((at[0]-center[0]-0.01).abs()<1e-6 && (at[1]-center[1]+0.02).abs()<1e-6);
        }
        let mut state=PaperState::default();
        send(&mut state,keyboard::Key::Character("g".into()));
        send(&mut state,keyboard::Key::Named(keyboard::key::Named::Escape));
        assert!(!matches!(press_at(&drawing,&mut state,end),Some(Message::MoveOnSheet(..))));
    }

    #[test]
    fn a_change_of_a_sheet_is_one_step_to_take_back() {
        let (mut app, sheet, _, _) = sheet_with_plan(false);
        app.annotates = true;
        let at = |app: &App| app.document.sheet(&sheet).unwrap().views[0].at;
        let start = at(&app);
        // dragged twice: every drag is a step, however many moves of the pointer it had
        for to in [0.10, 0.25] {
            let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(0))));
            for k in 0..5 {
                let _ = app.update(Message::DragOnSheet(sheet.clone(), 0, [to + 0.002 * k as f64, 0.1]));
            }
        }
        let second = at(&app);
        let _ = app.update(Message::Undo);
        let first = at(&app);
        assert!((first[0] - 0.108).abs() < 0.01 && first != second, "{first:?} {second:?}");
        let _ = app.update(Message::Undo);
        assert_eq!(at(&app), start);
        let _ = app.update(Message::Redo);
        let _ = app.update(Message::Redo);
        assert_eq!(at(&app), second);
        // moved by the keyboard twice in a row: two steps
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [0.30, 0.2]));
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [0.33, 0.2]));
        let _ = app.update(Message::Undo);
        assert!((at(&app)[0] - 0.30).abs() < 0.01);
        // the sheet itself removed, and back
        let _ = app.update(Message::RemoveSheet(sheet.clone()));
        assert!(app.document.sheet(&sheet).is_none());
        let _ = app.update(Message::Undo);
        assert_eq!(app.document.sheet(&sheet).unwrap().views.len(), 1);
        // a sheet just made and taken back: its tab closes
        let _ = app.update(Message::NewSheet("Details"));
        let made = app.active_doc_sheet.clone().unwrap();
        let _ = app.update(Message::Undo);
        assert!(app.document.sheet(&made).is_none() && !app.open_doc_sheets.contains(&made));
    }

    #[test]
    fn double_click_activates_a_placed_view() {
        let (_, _, _, drawing) = sheet_with_plan(false);
        let at = Fit::of(drawing.sheet.paper, bounds().size()).point([0.20, 0.15]);
        let mut state = PaperState::default();
        assert!(matches!(press_at(&drawing, &mut state, at), Some(Message::PickOnSheet(Some(SheetPick::View(0))))));
        assert!(matches!(press_at(&drawing, &mut state, at), Some(Message::OpenPlan(path)) if path == drawing.placed[0].plan));
    }

    #[test]
    fn a_drag_on_a_placed_view_moves_it() {
        let (_, _, _, drawing) = sheet_with_plan(false);
        // the frame: the 8 x 5 m room at 1:50 (a floor plan's usual scale in the drawing
        // standard), with 5 mm around it, in the middle of A3
        let (lo, hi, middle) = drawing.frame(0);
        assert!((hi[0] - lo[0] - 0.17).abs() < 1e-9 && (hi[1] - lo[1] - 0.11).abs() < 1e-9, "{lo:?} {hi:?}");
        assert_eq!(middle, [4.0, 2.5]);
        assert_eq!(drawing.view_at([0.21, 0.1485]), Some(0));
        assert_eq!(drawing.view_at([0.03, 0.03]), None);
        // press on the view (which picks it), move 20 mm right: it follows the pointer
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let mut state = PaperState::default();
        let picked = press_at(&drawing, &mut state, fit.point([0.20, 0.15]));
        assert!(matches!(picked, Some(Message::PickOnSheet(Some(SheetPick::View(0))))), "{picked:?}");
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: Point::ORIGIN });
        let action = canvas::Program::update(&drawing, &mut state, &moved, bounds(), mouse::Cursor::Available(fit.point([0.22, 0.15]))).expect("a move");
        let Some(Message::DragOnSheet(_, 0, at)) = action.into_inner().0 else { panic!("no move") };
        assert!((at[0] - 0.23).abs() < 1e-6 && (at[1] - 0.1485).abs() < 1e-6, "{at:?}");
    }

    #[test]
    fn two_clicks_with_the_dimension_tool_measure_between_snapped_corners() {
        let (mut app, sheet, plan, drawing) = sheet_with_plan(true);
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        // a few pixels off the room's lower left and lower right corners: they snap
        let corner = |q: [f64; 2]| fit.point(drawing.to_paper(0, q)) + Vector::new(3.0, -2.0);
        let mut state = PaperState::default();
        assert!(press_at(&drawing, &mut state, corner([0.0, 0.0])).is_none());
        assert_eq!(state.first, Some((0, [0.0, 0.0])));
        let message = press_at(&drawing, &mut state, corner([8.0, 0.0])).expect("a dimension");
        assert!(matches!(&message, Message::AddDimension(p, [0.0, 0.0], [8.0, 0.0]) if *p == plan), "{message:?}");
        let _ = app.update(message);
        let dimensions = &app.document.plan(&plan).unwrap().dimensions;
        assert_eq!(dimensions.len(), 1);
        assert_eq!(dimensions[0].length(), 8.0);
        // Escape drops a first point, then switches the tool off
        let mut state = PaperState::default();
        let _ = press_at(&drawing, &mut state, corner([0.0, 0.0]));
        let escape = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Escape),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        });
        let _ = canvas::Program::update(&drawing, &mut state, &escape, bounds(), mouse::Cursor::Unavailable);
        assert_eq!(state.first, None);
        let action = canvas::Program::update(&drawing, &mut state, &escape, bounds(), mouse::Cursor::Unavailable).expect("off");
        assert!(matches!(action.into_inner().0, Some(Message::DimensionTool(false))));
        let _ = app.update(Message::DimensionTool(true));
        assert!(app.dimension_tool);
        let _ = sheet;
    }

    /// A sheet of two views beside each other: the plan, with a text in it, and its legend.
    fn sheet_with_two() -> (App, Arc<str>, Arc<str>) {
        let (mut app, sheet, plan, _) = sheet_with_plan(false);
        let _ = app.update(Message::PlaceOnSheet(sheet.clone(), plan.clone()));
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 0, [0.12, 0.2]));
        let _ = app.update(Message::MoveOnSheet(sheet.clone(), 1, [0.30, 0.2]));
        let _ = app.update(Message::AddNote(plan.clone(), [3.0, 2.0], "Living".into()));
        let _ = app.update(Message::PickOnSheet(None));
        (app, sheet, plan)
    }

    /// Presses at `from`, moves to `to` and lets go, each message handled before the next.
    fn drag(app: &mut App, from: Point, to: Point) {
        let mut state = PaperState::default();
        let half = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        let moved = |at| iced::Event::Mouse(mouse::Event::CursorMoved { position: at });
        let left = mouse::Button::Left;
        for (event, at) in [(iced::Event::Mouse(mouse::Event::ButtonPressed(left)), from), (moved(half), half), (moved(to), to), (iced::Event::Mouse(mouse::Event::ButtonReleased(left)), to)] {
            let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            let said = canvas::Program::update(&drawing, &mut state, &event, bounds(), mouse::Cursor::Available(at)).and_then(|a| a.into_inner().0);
            if let Some(message) = said {
                let _ = app.update(message);
            }
        }
        assert_eq!(state.over, None);
    }

    #[test]
    fn a_box_on_a_sheet_takes_views_and_what_is_picked_moves_and_goes_as_one() {
        use SheetPick::*;
        let (mut app, sheet, _) = sheet_with_two();
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let px = |x: f64, y: f64| fit.point([x, y]);
        let (lo, hi, _) = drawing.frame(0);
        let (_, right, _) = drawing.frame(1);
        // to the right: what lies wholly in it; to the left also what it touches
        // (half over the second view, with its text, but not over its title)
        drag(&mut app, px(lo[0] - 0.01, hi[1] + 0.01), px(right[0] - 0.005, lo[1] - 0.001));
        assert_eq!((app.picked_on_sheet(), app.sheet_pick), (vec![View(0)], Some(View(0))));
        drag(&mut app, px(right[0] - 0.02, lo[1] - 0.02), px(hi[0] - 0.01, hi[1] + 0.01));
        assert_eq!((app.picked_on_sheet(), app.sheet_pick), (vec![View(0), View(1)], None));
        // picked, the views are blue in the drawing kept under the canvas too
        let lit = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        assert_eq!(lit.picks, [View(0), View(1)]);
        assert!(app.sheet_properties(app.theme.palette(), Language::English).is_some());
        // one of them dragged: both go, and that is one step
        let at = |app: &App| app.document.sheet(&sheet).unwrap().views.iter().map(|v| v.at).collect::<Vec<_>>();
        let before = at(&app);
        drag(&mut app, px(0.12, 0.2), px(0.14, 0.17));
        for (a, b) in before.iter().zip(at(&app)) {
            assert!((b[0] - a[0] - 0.02).abs() < 1e-6 && (b[1] - a[1] + 0.03).abs() < 1e-6, "{a:?} {b:?}");
        }
        assert_eq!(app.picked_on_sheet().len(), 2);
        let _ = app.update(Message::Undo);
        for (a, b) in before.iter().zip(at(&app)) {
            assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9, "{a:?} {b:?}");
        }
        // a click on one of them picks that alone
        let _ = app.update(Message::PickAllOnSheet(vec![View(0), View(1)]));
        drag(&mut app, px(0.30, 0.2), px(0.30, 0.2));
        assert_eq!(app.sheet_pick, Some(View(1)));
        // all of it goes at once, and comes back in one step
        let _ = app.update(Message::PickAllOnSheet(vec![View(0), View(1)]));
        let _ = app.update(Message::DeletePicked);
        assert!(at(&app).is_empty() && app.picked_on_sheet().is_empty());
        let _ = app.update(Message::Undo);
        assert_eq!(at(&app).len(), 2);
    }

    #[test]
    fn ctrl_adds_on_a_sheet_and_a_box_within_a_view_takes_its_texts() {
        use SheetPick::*;
        let (mut app, _, plan) = sheet_with_two();
        let drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
        let fit = Fit::of(drawing.sheet.paper, bounds().size());
        let (first, second) = (fit.point([0.12, 0.21]), fit.point([0.30, 0.21]));
        // a click on each with Ctrl, and once more on the first
        app.modifiers = keyboard::Modifiers::CTRL;
        drag(&mut app, first, first);
        drag(&mut app, second, second);
        assert_eq!(app.picked_on_sheet(), [View(0), View(1)]);
        drag(&mut app, first, first);
        assert_eq!(app.picked_on_sheet(), [View(1)]);
        // a box within the first view takes the text in it, not the view
        let note = drawing.note_box_for_tests(&fit, 0, 0);
        let (a, b) = (Point::new(note.x - 3.0, note.y - 3.0), Point::new(note.x + note.width + 3.0, note.y + note.height + 3.0));
        drag(&mut app, a, b);
        assert_eq!(app.picked_on_sheet(), [View(1), Note(0, 0)]);
        // a picked view has its own texts along, so they are not picked beside it
        let _ = app.update(Message::PickAllOnSheet(vec![Note(0, 0), View(0), Note(1, 0), View(0)]));
        assert_eq!(app.picked_on_sheet(), [View(0), Note(1, 0)]);
        // the same text on both views goes once
        let _ = app.update(Message::AddNote(plan.clone(), [5.0, 3.0], "Kitchen".into()));
        let _ = app.update(Message::PickAllOnSheet(vec![Note(0, 0), Note(1, 0)]));
        let _ = app.update(Message::DeletePicked);
        assert_eq!(app.document.view_notes(&plan).unwrap().iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["Kitchen"]);
    }

    #[test]
    fn turned_texts_are_kept_while_a_sheet_is_zoomed() {
        let (mut app, _, plan) = sheet_with_two();
        let letters = |app: &App, zoom: f64, pan: [f64; 2]| {
            let mut drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            (drawing.zoom, drawing.pan) = (zoom, pan);
            drawing.letters_for_tests()
        };
        let _ = app.update(Message::AddNote(plan.clone(), [5.0, 3.0], "Kitchen".into()));
        let (upright, none) = letters(&app, 8.0, [0.0; 2]);
        assert_eq!(none, 0, "upright texts are written on the canvas");
        let k = app.document.view_notes(&plan).unwrap().iter().position(|n| n.text == "Kitchen").unwrap();
        assert!(app.document.turn_note(&plan, k, 0.7, &|q| q));
        let (turned, large) = letters(&app, 8.0, [0.0; 2]);
        assert!(turned != upright && large > 7 * 4, "its letters are shapes: {large}");
        // zoomed or moved it is the same drawing; far out each text is one stroke, a box
        assert_eq!(letters(&app, 9.0, [30.0, 5.0]).0, turned);
        assert_eq!(letters(&app, 0.2, [0.0; 2]), (turned, 2 * 2));
        assert_eq!(letters(&app, 8.0, [50_000.0, 0.0]).1, 0, "nothing of it is in sight");
        // picked it is drawn again
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::Note(0, k))));
        assert_ne!(letters(&app, 8.0, [0.0; 2]).0, turned);
    }

    #[test]
    fn turned_figures_of_dimensions_are_kept_while_a_sheet_is_zoomed() {
        let (mut app, _, plan) = sheet_with_two();
        let letters = |app: &App, zoom: f64, aligned: bool| {
            let mut drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            drawing.zoom = zoom;
            drawing.styles.iter_mut().for_each(|s| s.aligned_text = aligned);
            drawing.letters_for_tests()
        };
        let none = letters(&app, 8.0, true);
        app.document.add_dimension(&plan, [0.0, 0.0], [4.0, 0.0]);
        assert_eq!(letters(&app, 8.0, true).1, none.1, "a level figure is written on the canvas");
        app.document.add_dimension(&plan, [0.0, 0.0], [4.0, 3.0]);
        let turned = letters(&app, 8.0, true);
        assert!(turned.1 > none.1 + 4 * 4, "5000 in shapes, on both views: {turned:?}");
        assert_eq!(letters(&app, 9.0, true).0, turned.0);
        assert_eq!(letters(&app, 8.0, false).1, none.1, "a style whose figures stay upright");
    }

    #[test]
    fn grid_lines_are_kept_with_the_cuts_of_a_sheet() {
        let (app, _, _) = sheet_with_two();
        let under = |zoom: f64, grids: &[&str]| {
            let mut drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            drawing.zoom = zoom;
            drawing.placed[0].datums = grids.iter().enumerate().map(|(k, name)| crate::drawing2d::Datum2 {
                name: (*name).into(), a: [k as f64, 0.0], b: [k as f64, 5.0], level: None, via: Vec::new(), bare: [false, true],
            }).collect();
            drawing.under_for_tests()
        };
        let (none, one, two) = (under(1.0, &[]), under(1.0, &["A"]), under(1.0, &["A", "B"]));
        assert!(one.1 > none.1 && two.1 > one.1, "a line in dashes and a bubble each: {none:?} {one:?} {two:?}");
        assert!(none.0 != one.0 && one.0 != two.0, "drawn again when they change");
        assert_eq!(under(1.4, &["A"]).0, one.0, "not when the sheet is zoomed");
    }

    /// The stamp of the sheet its tab shows, and where it lies; the drawing is let go again, as
    /// that of a frame is before the next.
    fn sheet_now(app: &App) -> (u64, f64, [f64; 2]) {
        let path = app.active_doc_sheet.clone().unwrap();
        let drawing = app.sheet_shown(&path, app.theme.palette(), Language::English).unwrap();
        (drawing.keys.made.0, drawing.zoom, drawing.pan)
    }

    #[test]
    fn a_step_of_the_wheel_gathers_nothing_of_a_sheet_again() {
        let (mut app, _, plan) = sheet_with_two();
        let (first, ..) = sheet_now(&app);
        for k in 1..20 {
            let (zoom, pan) = (1.0 + 0.1 * f64::from(k), [3.0 * f64::from(k), -2.0]);
            let _ = app.update(Message::NavigateSheet { zoom, pan });
            assert_eq!(sheet_now(&app), (first, zoom, pan), "the drawing of the frame before, where it lies now");
        }
        // anything else and it is gathered anew, whatever comes with it before the next frame
        let _ = app.update(Message::AddNote(plan.clone(), [5.0, 3.0], "Kitchen".into()));
        let _ = app.update(Message::NavigateSheet { zoom: 1.0, pan: [0.0; 2] });
        let (second, ..) = sheet_now(&app);
        assert_ne!(second, first);
        let path = app.active_doc_sheet.clone().unwrap();
        let _ = app.update(Message::NavigateSheet { zoom: 1.1, pan: [0.0; 2] });
        let shown = app.sheet_shown(&path, app.theme.palette(), Language::English).unwrap();
        assert!(shown.keys.made.0 == second && shown.placed[0].notes.iter().any(|n| n.text == "Kitchen"));
        drop(shown);
        let _ = app.update(Message::NavigateSheet { zoom: 1.2, pan: [0.0; 2] });
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(1))));
        assert_eq!(app.sheet_shown(&path, app.theme.palette(), Language::English).unwrap().picks, [SheetPick::View(1)]);
        // a frame without a message, and one in another language
        let still = sheet_now(&app).0;
        assert_ne!(sheet_now(&app).0, still);
        let kept = sheet_now(&app).0;
        let _ = app.update(Message::NavigateSheet { zoom: 1.0, pan: [0.0; 2] });
        assert_ne!(app.sheet_shown(&path, app.theme.palette(), Language::Dutch).unwrap().keys.made.0, kept);
        // and a view that was cut again
        let kept = sheet_now(&app).0;
        let _ = app.update(Message::NavigateSheet { zoom: 1.0, pan: [0.0; 2] });
        let again = Arc::new(crate::drawing::Cut::clone(&app.cuts[&*plan]));
        app.cuts.insert(plan.to_string(), again);
        assert_ne!(sheet_now(&app).0, kept);
    }

    #[test]
    fn lines_drawn_on_a_view_are_kept_with_the_cuts_of_a_sheet() {
        use crate::document::{Shape, ShapeKind};
        let (app, _, _) = sheet_with_two();
        let under = |zoom: f64, lines: usize, shape: Option<ShapeKind>| {
            let mut drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            drawing.zoom = zoom;
            // a hexagon round (4, 2), or some of its sides
            let corner = |k: usize| {
                let (sin, cos) = (std::f64::consts::TAU * k as f64 / 6.0).sin_cos();
                [4.0 + cos, 2.0 + sin]
            };
            drawing.placed[0].lines = (0..lines).map(|k| [corner(k), corner(k + 1)]).collect();
            drawing.placed[0].shapes = shape.map(|kind| Shape { kind, first: 0, count: lines }).into_iter().collect();
            drawing.under_for_tests()
        };
        let (none, some, more) = (under(1.0, 0, None), under(1.0, 3, None), under(1.0, 6, None));
        assert_eq!((some.1 - none.1, more.1 - none.1), (3 * 2, 6 * 2), "two triangles a line");
        assert!(none.0 != some.0 && some.0 != more.0, "drawn again when they change");
        assert_eq!(under(1.4, 3, None).0, some.0, "not when the sheet is zoomed");
        let region = under(1.0, 6, Some(ShapeKind::Region));
        assert_eq!(region.1 - more.1, 4, "its face under its sides");
        assert!(region.0 != more.0);
        assert!(under(1.0, 6, Some(ShapeKind::Circle)).1 > more.1 + 10, "round, not in six sides");
    }

    #[test]
    fn a_view_without_hatch_draws_its_faint_and_covered_lines_too() {
        let (app, _, _) = sheet_with_two();
        let under = |hatched: bool, faint: usize, hidden: usize| {
            let mut drawing = app.paper_drawing(app.theme.palette(), Language::English).unwrap();
            let line = |k: usize| [[1.0, 1.0 + 0.1 * k as f32], [6.0, 1.0 + 0.1 * k as f32]];
            let mut cut = crate::drawing::Cut::clone(drawing.placed[0].cut.as_ref().unwrap());
            cut.stamp = crate::drawing::Stamp::new();
            cut.faint_below = (0..faint).map(line).collect();
            cut.hidden = (0..hidden).map(line).collect();
            drawing.placed[0].cut = Some(Arc::new(cut));
            drawing.placed[0].rules.hatched = hatched;
            drawing.under_for_tests().1
        };
        // an elevation hatches nothing; its existing work is there all the same, as on paper
        for hatched in [true, false] {
            let plain = under(hatched, 0, 0);
            assert_eq!(under(hatched, 3, 0), plain + 3 * 2, "faint, hatched {hatched}");
            assert!(under(hatched, 0, 1) > plain + 4 * 2, "in dashes, hatched {hatched}");
        }
    }

    #[test]
    fn a_picked_view_is_drawn_again_in_the_layer_under_the_sheet() {
        let (mut app, _, _) = sheet_with_two();
        let key = |app: &App| app.paper_drawing(app.theme.palette(), Language::English).unwrap().under_key_for_tests();
        let plain = key(&app);
        let _ = app.update(Message::PickOnSheet(Some(SheetPick::View(1))));
        let picked = key(&app);
        assert_ne!(plain, picked);
        let _ = app.update(Message::PickOnSheet(None));
        assert_eq!(key(&app), plain);
    }
}
