#![allow(dead_code)]
use suite_library::house::*;
use crate::app::ext::*;
use crate::app::kinds::library::house::BlockEdit;
use crate::app::{App, Message};
use bim_library::house::{Terminator};
use bim_library::{Lang};
use openaec_ui::Language;

use suite_library::{LibrariesMessage, Source};


#[test]
fn what_is_typed_is_taken_when_the_style_still_holds_together() {
    let mut app = App::default();
    let lang = Lang::En;
    let _ = app.house_update(HouseMessage::Typed(Typed::Name, "3BM Bouwkunde".into(), lang));
    let _ = app.house_update(HouseMessage::Typed(Typed::City, "Dordrecht".into(), lang));
    assert_eq!((app.house.company.name.as_str(), app.house.company.city.as_str()), ("3BM Bouwkunde", "Dordrecht"));
    // a name cannot be empty: what is typed stays in its field, the style as it was
    let _ = app.house_update(HouseMessage::Typed(Typed::Name, "".into(), lang));
    assert_eq!((app.house.company.name.as_str(), app.house_view.draft.clone(), app.house_view.refused.is_some()), ("3BM Bouwkunde", Some((Typed::Name, String::new())), true));
    let _ = app.house_update(HouseMessage::Typed(Typed::Name, "3BM".into(), lang));
    assert_eq!((app.house.company.name.as_str(), app.house_view.draft.clone(), app.house_view.refused.clone()), ("3BM", None, None));
    // sizes are numbers; a title block wider than the smallest sheet is refused
    let _ = app.house_update(HouseMessage::Typed(Typed::TextHeight, "3,5".into(), lang));
    assert_eq!(app.house.dimensions.text_height, 3.5);
    let _ = app.house_update(HouseMessage::Typed(Typed::TextHeight, "hoog".into(), lang));
    let _ = app.house_update(HouseMessage::Typed(Typed::BlockWidth, "400".into(), lang));
    assert_eq!((app.house.dimensions.text_height, app.house.title_block.width, app.house_view.refused.is_some()), (3.5, 180.0, true));
    let _ = app.house_update(HouseMessage::Terminator(Terminator::Arrow));
    assert_eq!(app.house.dimensions.terminator, Terminator::Arrow);
}

#[test]
fn the_drawings_write_their_dimensions_as_the_house_style_says() {
    use crate::document::Tick;
    let mut app = App::default();
    app.new_model("Level 0");
    app.keep_model_history();
    let look = |app: &App| {
        let s = app.document.dimension_style(0);
        (s.tick, s.tick_size, s.size, s.gap, s.extension)
    };
    let start = look(&app);
    // a change in the house style changes that on the drawings, and nothing else
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::TextHeight, "3,5".into(), Lang::En)));
    assert_eq!(look(&app), (start.0, start.1, 0.0035, start.3, start.4));
    let _ = app.update(Message::House(HouseMessage::Terminator(Terminator::Arrow)));
    assert_eq!((look(&app).0, look(&app).1), (Tick::Arrow, app.house.dimensions.terminator_size / 1000.0));
    // one step takes both back
    let _ = app.update(Message::Undo);
    assert_eq!((look(&app).0, app.house.dimensions.terminator), (start.0, Terminator::Tick));
    // the button gives the drawings all of it; then there is nothing left to give
    let shown = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.house_pane(app.theme.palette(), Language::English)).find("Use on the drawings").is_ok();
    assert!(shown(&app));
    let _ = app.update(Message::House(HouseMessage::UseDimensions));
    let d = app.house.dimensions.clone();
    assert_eq!(look(&app), (Tick::Slash, d.terminator_size / 2000.0, 0.0035, d.gap / 1000.0, d.overshoot / 1000.0));
    assert!(!shown(&app));
}

/// The height and the typeface of the text last put on `plan`, and those of its first label.
fn letters(app: &App, plan: &str) -> [(f64, String); 2] {
    [app.document.view_notes(plan).unwrap().last().unwrap(), &app.document.view_tags(plan)[0]].map(|n| (n.size, n.face.family.to_string()))
}

#[test]
fn texts_and_labels_follow_the_text_style_and_the_typeface_of_the_house_style_in_one_step() {
    use crate::app::kinds::library::standards::{Field, Setting, StandardMessage};
    let (mut app, plan) = crate::app::product_tests::modeller::dim_refs::dimensioned();
    assert!(app.document.add_note(&plan, [1.0, 1.0], "Note"));
    assert!(app.label_element(&plan, bim_core::ElementId(1), "Name and level"));
    app.tag_plans();
    app.keep_model_history();
    let both = |size: f64, family: &str| [(size, family.to_string()), (size, family.to_string())];
    // by itself, and with a change of the style that is not about letters: as every drawing is
    assert_eq!(letters(&app, &plan), both(crate::document::NOTE_HEIGHT, ""));
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::City, "Town".into(), Lang::En)));
    assert_eq!(letters(&app, &plan), both(crate::document::NOTE_HEIGHT, ""));
    let written = serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap();
    assert!(!written.contains("annotation_types"), "no letters are made the project's own");
    // the typeface for running text
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::TextFont, "Arial".into(), Lang::En)));
    assert_eq!(letters(&app, &plan), both(0.0025, "Arial"));
    // the height of the text style, which keeps its name
    let _ = app.update(Message::Standard(StandardMessage::Pick(Setting::TextStyle("2.5".into()))));
    let _ = app.update(Message::Standard(StandardMessage::Typed(Field::Height, "3".into(), Lang::En)));
    let _ = app.update(Message::Standard(StandardMessage::Done));
    assert_eq!(letters(&app, &plan), both(0.003, "Arial"));
    // what is put on the drawing now is as the rest
    assert!(app.document.add_note(&plan, [2.0, 1.0], "Later"));
    assert_eq!(letters(&app, &plan), both(0.003, "Arial"));
    assert!(app.document.remove_note(&plan, 1));
    // each is one step to take back
    let _ = app.update(Message::Undo);
    assert_eq!((letters(&app, &plan), app.standard.text_style("2.5").unwrap().height), (both(0.0025, "Arial"), 2.5));
    let _ = app.update(Message::Undo);
    assert_eq!((letters(&app, &plan), app.house.fonts.text.as_str()), (both(0.0025, ""), "Inter"));
    let _ = app.update(Message::Redo);
    assert_eq!(letters(&app, &plan), both(0.0025, "Arial"));
}

#[test]
fn a_label_type_of_a_drawing_set_is_as_high_as_its_text_style_is_and_not_as_it_is_called() {
    let (mut app, _) = crate::app::product_tests::modeller::dim_refs::dimensioned();
    let set = app.library.drawing_sets.iter().find(|s| s.labels.iter().any(|l| l.key == "member")).expect("a set with a member label").clone();
    let member = set.label("member").unwrap();
    assert_eq!(member.text_style, "2.5");
    app.standard.text_styles.iter_mut().find(|t| t.key == "2.5").unwrap().height = 1.8;
    app.house.fonts.text = "Arial".into();
    assert!(app.use_drawing_set_labels(&set.key, Lang::En) > 0);
    let ty = app.document.label_type(member.names.get(Lang::En)).unwrap();
    assert!((ty.size - 0.0018).abs() < 1e-12, "{}", ty.size);
    assert_eq!(&*ty.face.family, "Arial");
}

#[test]
fn a_new_project_starts_with_the_letters_of_the_house_style_and_an_opened_one_keeps_its_own() {
    let mut app = App::default();
    // (a level gets its plan in the Modeller)
    app.modeller.in_modeller = true;
    app.new_model("Level 0");
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::TextFont, "Arial".into(), Lang::En)));
    let _ = app.update(Message::House(HouseMessage::Keep));
    app.new_model("Level 0");
    let plan = app.document.plans()[0].path.clone();
    assert!(app.document.add_note(&plan, [1.0, 1.0], "Note"));
    let face = |app: &App| app.document.text_types()[0].face.family.to_string();
    assert_eq!((face(&app), &*app.document.view_notes(&plan).unwrap()[0].face.family), ("Arial".to_string(), "Arial"));
    // a project of before this: its file says nothing of letters, only what its house style is
    let mut opened = App::default();
    opened.new_model("Level 0");
    opened.adopt_house(&serde_json::to_value(&app.house).unwrap());
    assert_eq!((opened.house.fonts.text.as_str(), face(&opened)), ("Arial", String::new()));
}

#[test]
fn the_house_style_names_the_hatch_standard_and_the_project_hatches_by_it() {
    let mut app = App::default();
    let chosen = |app: &App| app.library.hatch_standard().map(|s| s.key.clone());
    assert_eq!((app.house.hatch_standard.clone(), chosen(&app)), (None, Some("openaec".to_string())));
    let _ = app.house_update(HouseMessage::HatchStandard(Some("nen47".into())));
    assert_eq!((app.house.hatch_standard.as_deref(), chosen(&app)), (Some("nen47"), Some("nen47".to_string())));
    // one the project does not have is not named
    let _ = app.house_update(HouseMessage::HatchStandard(Some("din".into())));
    assert_eq!(app.house.hatch_standard.as_deref(), Some("nen47"));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.house_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Hatches by").is_ok(), "the label");
        assert!(pane.find("Hatches").is_ok(), "the caption");
    }
    // none: the library chooses, and what it had chosen stays
    let _ = app.house_update(HouseMessage::HatchStandard(None));
    assert_eq!((app.house.hatch_standard.clone(), chosen(&app)), (None, Some("nen47".to_string())));
    // a house style taken from a project's file brings its standard along
    let mut other = App::default();
    let mut style = other.house.clone();
    style.hatch_standard = Some("nen47".into());
    other.adopt_house(&serde_json::to_value(&style).unwrap());
    assert_eq!(chosen(&other), Some("nen47".to_string()));
}

#[test]
fn a_new_project_starts_with_the_kept_house_style_not_that_of_the_project_before() {
    let mut app = App::default();
    app.new_model("Level 0");
    let _ = app.update(Message::House(HouseMessage::Style("3bm".into())));
    let _ = app.update(Message::House(HouseMessage::Keep));
    // a project with another style was open
    let _ = app.update(Message::House(HouseMessage::Style("openaec".into())));
    let _ = app.update(Message::NewModel("Ground"));
    assert_eq!(app.house.key, "3bm");
    assert!(app.house.has_stamp());
}

#[test]
fn a_file_opened_after_the_project_of_an_office_has_not_the_house_style_of_that_office() {
    let mut app = App::default();
    let usual = app.house.company.name.clone();
    app.new_model("Level 0");
    let _ = app.house_update(HouseMessage::Typed(Typed::Name, "Another office".into(), Lang::En));
    let materials = app.library.materials.len();
    app.library.materials.pop();
    let model = |name: &str| std::sync::Arc::new(crate::model::Model::new(std::path::PathBuf::from(name), "IFC", vec![suite_modeller::take_over::boxed(7, [0.0; 3], [6.0, 0.3, 3.0])]));
    // a file beside it is of the same project
    app.add_model(model("beside.ifc"));
    assert_eq!(app.house.company.name, "Another office");
    app.set_model(model("other.ifc"));
    assert_eq!((app.house.company.name.as_str(), app.library.materials.len()), (usual.as_str(), materials));
}

#[test]
fn a_whole_house_style_is_chosen_and_the_drawing_frame_apart() {
    let mut app = App::default();
    app.new_model("Level 0");
    app.keep_model_history();
    let _ = app.update(Message::House(HouseMessage::Style("3bm".into())));
    assert_eq!((app.house.company.name.as_str(), app.house.colour("primary"), app.house.has_stamp()), ("3BM", Some([53, 14, 53]), true));
    // the frame of the other office alone, and back to its own
    let _ = app.update(Message::House(HouseMessage::Frame("openaec".into())));
    assert_eq!((app.house.company.name.as_str(), app.house.has_stamp(), app.house.framed().company.name.as_str()), ("3BM", false, "OpenAEC"));
    let _ = app.update(Message::House(HouseMessage::Frame("3bm".into())));
    assert!(app.house.frame.is_none() && app.house.has_stamp());
    // what the project changes differs, until it takes the style again or keeps it
    let shown = |app: &App, word: &str| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.house_pane(app.theme.palette(), Language::English)).find(word).is_ok();
    assert!(!shown(&app, "Back to the house style") && shown(&app, "Use for every new project"));
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::City, "Town".into(), Lang::Nl)));
    assert!(shown(&app, "Back to the house style"));
    let _ = app.update(Message::House(HouseMessage::Keep));
    assert!(!shown(&app, "Back to the house style") && !shown(&app, "Use for every new project"));
    // a new project starts with the style kept last; with none kept, with the suite's own
    assert_eq!(crate::app::kinds::library::house::first_style(app.house_styles.clone()), app.whole_house());
    assert_eq!(crate::app::kinds::library::house::first_style(Vec::new()).key, "openaec");
    let _ = app.update(Message::House(HouseMessage::Style("openaec".into())));
    let _ = app.update(Message::House(HouseMessage::Style("3bm".into())));
    assert_eq!(app.house.company.city, "Town", "as it was kept");
    // each choice is a step to take back
    let _ = app.update(Message::Undo);
    assert_eq!(app.house.key, "openaec");
}

#[test]
fn the_house_style_takes_a_brand_file_of_the_blueprint() {
    let mut app = App::default();
    let brand = "brand:\n  name: \"OpenAEC Foundation\"\ncolors:\n  primary: \"#D97706\"\n  text_dark: \"#36363E\"\nfonts:\n  heading: \"SpaceGrotesk-Bold\"\n  body: \"Inter-Regular\"\n";
    let _ = app.house_update(HouseMessage::BrandRead(Some(Ok(brand.to_string()))));
    assert_eq!((app.house.company.name.as_str(), app.house.colour("primary"), app.house.colour("text"), app.house.fonts.heading.as_str()), ("OpenAEC Foundation", Some([0xD9, 0x77, 0x06]), Some([0x36, 0x36, 0x3E]), "SpaceGrotesk"));
    assert_eq!((app.house_view.brand.as_deref(), app.house_view.refused.clone()), (Some("5"), None));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.house_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Take from a file").is_ok() && pane.find("Save as a file").is_ok() && pane.find("brand.yaml: 5").is_ok());
    }
    // a file that could not be read, or says nothing of a house style, changes nothing and says so
    let before = app.house.clone();
    let _ = app.house_update(HouseMessage::BrandRead(Some(Err("no such file".into()))));
    assert_eq!((app.house_view.refused.as_deref(), &app.house), (Some("no such file"), &before));
    let _ = app.house_update(HouseMessage::BrandRead(Some(Ok("margins:\n  top_mm: 20\n".into()))));
    assert!(app.house_view.refused.is_some() && app.house == before);
    // nothing picked: nothing happens
    let _ = app.house_update(HouseMessage::BrandRead(None));
    let _ = app.house_update(HouseMessage::BrandSaved(None));
    assert_eq!(app.house, before);
    // saved: the pane says where
    let _ = app.house_update(HouseMessage::BrandSaved(Some(Ok("brand.yaml".to_string()))));
    assert_eq!((app.house_view.brand.as_deref(), app.house_view.refused.clone()), (Some("brand.yaml"), None));
}

#[test]
fn a_colour_is_set_added_and_removed() {
    let mut app = App::default();
    let _ = app.house_update(HouseMessage::Colour("primary".into()));
    let _ = app.house_update(HouseMessage::Typed(Typed::Hex, "#a0522d".into(), Lang::Nl));
    let _ = app.house_update(HouseMessage::Typed(Typed::ColourName, "huiskleur".into(), Lang::Nl));
    let primary = app.house.colours.iter().find(|c| c.key == "primary").unwrap();
    assert_eq!((primary.rgb, primary.names.nl.as_str(), primary.names.en.as_str()), ([160, 82, 45], "huiskleur", "primary"));
    // what is no colour is not taken
    let _ = app.house_update(HouseMessage::Typed(Typed::Hex, "#a05".into(), Lang::Nl));
    assert_eq!(app.house.colour("primary"), Some([160, 82, 45]));
    // a role is not removed; a colour of the office's own is
    let colours = app.house.colours.len();
    let _ = app.house_update(HouseMessage::RemoveColour);
    assert_eq!(app.house.colours.len(), colours);
    let _ = app.house_update(HouseMessage::AddColour);
    assert_eq!((app.house.colours.len(), app.house_view.colour.as_deref()), (colours + 1, Some("own-1")));
    let _ = app.house_update(HouseMessage::RemoveColour);
    assert_eq!((app.house.colours.len(), app.house_view.colour.clone()), (colours, None));
}

#[test]
fn a_house_style_goes_to_another_project_as_a_file_of_its_own() {
    let mut app = App::default();
    let _ = app.house_update(HouseMessage::Typed(Typed::Name, "Office".into(), Lang::En));
    let _ = app.house_update(HouseMessage::Colour("primary".into()));
    let _ = app.house_update(HouseMessage::Typed(Typed::Hex, "#a0522d".into(), Lang::En));
    let bytes = house_bytes(&app.house, "Office.ifcx");
    let mut other = App::default();
    let _ = other.house_update(HouseMessage::FileRead(Some(("Office.ifcx".into(), bytes))));
    assert_eq!((&other.house, other.house_view.file.as_deref(), other.house_view.refused.clone()), (&app.house, Some("Office.ifcx"), None));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 3000.0), other.house_pane(other.theme.palette(), Language::English));
    assert!(pane.find("Save the house style…").is_ok() && pane.find("Open a house style…").is_ok() && pane.find("Office.ifcx").is_ok());
    drop(pane);
    // a file without one changes nothing and says so; no file picked says nothing
    for bytes in [b"no json".to_vec(), br#"{"data": []}"#.to_vec()] {
        let _ = other.house_update(HouseMessage::FileRead(Some(("x.ifcx".into(), bytes))));
        assert!(other.house_view.refused.is_some() && other.house_view.file.is_none() && other.house == app.house);
    }
    let _ = other.house_update(HouseMessage::FileSaved(Some(Ok("Copy.ifcx".into()))));
    let _ = other.house_update(HouseMessage::FileRead(None));
    assert_eq!((other.house_view.file.as_deref(), other.house_view.refused.clone()), (Some("Copy.ifcx"), None));
}

#[test]
fn a_house_style_has_sheet_formats_of_its_own_that_a_sheet_can_have() {
    let mut app = App::default();
    let formats = app.house.sheets.len();
    let _ = app.house_update(HouseMessage::Sheet("A3".into()));
    let _ = app.house_update(HouseMessage::AddSheet);
    assert_eq!((app.house.sheets.len(), app.house_view.sheet.as_deref()), (formats + 1, Some("A3-2")));
    for (field, typed) in [(Typed::SheetKey, "Strip"), (Typed::SheetWidth, "900"), (Typed::SheetMargin(0), "15")] {
        let _ = app.house_update(HouseMessage::Typed(field, typed.into(), Lang::En));
    }
    assert_eq!(app.house.sheet("Strip").map(|s| (s.width, s.height, s.margins[0])), Some((900.0, 297.0, 15.0)));
    // a sheet can be on it; the usual papers stay
    let papers = app.sheet_papers();
    assert!(papers.contains(&("Strip".to_string(), [0.9, 0.297])) && papers.iter().any(|p| p.0 == "A1"));
    // one its title block does not fit on is refused, as is a name another format has
    for (field, typed) in [(Typed::SheetWidth, "100"), (Typed::SheetKey, "A1")] {
        let _ = app.house_update(HouseMessage::Typed(field, typed.into(), Lang::En));
        assert!(app.house_view.refused.is_some() && app.house.sheet("Strip").is_some_and(|s| s.width == 900.0), "{typed}");
    }
    let _ = app.house_update(HouseMessage::RemoveSheet);
    assert_eq!(app.house.sheets.len(), formats);
    // the last one stays
    for _ in 0..formats + 1 {
        let _ = app.house_update(HouseMessage::RemoveSheet);
    }
    assert_eq!(app.house.sheets.len(), 1);
}

#[test]
fn the_company_page_shows_the_house_style_and_its_pane_sets_it() {
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Company));
    let _ = app.house_update(HouseMessage::Sheet("A1".into()));
    assert_eq!(app.sample_sheet().map(|s| s.key.as_str()), Some("A1"));
    assert_eq!((app.house_colour_tiles(app.theme.palette(), Language::English).len(), app.house_sheet_tiles(app.theme.palette()).len()), (7, 5));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.house_pane(app.theme.palette(), Language::English));
    assert!(pane.find("OpenAEC").is_ok() && pane.find("Trade register").is_ok() && pane.find("End of the dimension line").is_ok());
    assert!(pane.find("A1 · 841 × 594 mm · sample sheet").is_ok());
}

#[test]
fn the_house_style_is_kept_with_the_project_and_taken_back() {
    let mut app = App::default();
    app.new_model("Level 0");
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::Name, "3BM".into(), Lang::Nl)));
    // the file of the project holds it as a node, and a project that opens it takes it over
    let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).expect("the model shows").model.clone();
    let node = shown.project.types.iter().find(|n| n["attributes"].get(bim_library::house::HOUSE_STYLE).is_some()).expect("the house style's node");
    let mut other = App::default();
    other.adopt_house(&node["attributes"][bim_library::house::HOUSE_STYLE]);
    assert_eq!(other.house, app.house);
    // a change of it is a step to take back
    let _ = app.update(Message::Undo);
    assert_eq!(app.house.company.name, "OpenAEC");
    let _ = app.update(Message::Redo);
    assert_eq!(app.house.company.name, "3BM");
}

#[test]
fn the_rows_of_the_title_block_are_set_and_each_change_is_taken_back() {
    use bim_library::house::Field;
    let mut app = App::default();
    app.new_model("Level 0");
    app.keep_model_history();
    let rows = app.house.title_block.rows.len();
    let shown = |app: &App, word: &str| crate::app::test_ui_of(iced::Size::new(340.0, 4000.0), app.house_pane(app.theme.palette(), Language::English)).find(word).is_ok();
    assert!(shown(&app, "Add a row") && shown(&app, "Row down") && !shown(&app, "Row up"));
    let _ = app.update(Message::House(HouseMessage::Block(BlockEdit::AddRow)));
    assert_eq!((app.house.title_block.rows.len(), app.house_view.row), (rows + 1, 1));
    let _ = app.update(Message::House(HouseMessage::Block(BlockEdit::Field(0, Field::Phase))));
    let _ = app.update(Message::House(HouseMessage::Block(BlockEdit::AddCell)));
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::CellShare(1, 1), "2".into(), Lang::En)));
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::RowHeight(1), "6,5".into(), Lang::En)));
    let row = &app.house.title_block.rows[1];
    assert_eq!((row.height, row.cells[0].field, row.cells[1].share), (6.5, Field::Phase, 2.0));
    // a row the block does not fit the smallest sheet with is refused, and says so
    let _ = app.update(Message::House(HouseMessage::Typed(Typed::RowHeight(1), "500".into(), Lang::En)));
    assert!(app.house_view.refused.is_some() && app.house.title_block.rows[1].height == 6.5);
    // each a step of its own
    let _ = app.update(Message::Undo);
    assert_eq!(app.house.title_block.rows[1].height, 8.0);
    for _ in 0..4 {
        let _ = app.update(Message::Undo);
    }
    assert_eq!(app.house.title_block.rows.len(), rows);
    // the frame of another office has rows of its own
    let _ = app.update(Message::House(HouseMessage::Frame("3bm".into())));
    assert!(!shown(&app, "Add a row"));
}

#[test]
fn a_house_style_brings_its_pens_and_its_hatches_to_another_project() {
    use crate::app::kinds::library::materials::MaterialMessage;
    let mut app = App::default();
    app.new_model("Level 0");
    app.keep_model_history();
    let offers = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 4000.0), app.house_pane(app.theme.palette(), Language::English)).find("Keep for all projects").is_ok();
    assert!(!offers(&app));
    // an office draws with a pen of its own and hatches by a standard of its own
    assert_ne!(app.standard.pens[0].width, 0.15);
    app.standard.pens[0].width = 0.15;
    let _ = app.update(Message::Material(MaterialMessage::AddStandard));
    let key = app.library.hatch_standard().unwrap().key.clone();
    let _ = app.update(Message::House(HouseMessage::HatchStandard(Some(key.clone()))));
    assert!(offers(&app), "the pens are the house style's too");
    let _ = app.update(Message::House(HouseMessage::Keep));
    assert!(!offers(&app));
    // the next project starts so, and a file brings them to a project of another office
    app.new_model("Ground");
    let has = |app: &App| (app.standard.pens[0].width, app.library.hatch_standard().unwrap().key.clone(), app.house.hatch_standard.clone());
    assert_eq!(has(&app), (0.15, key.clone(), Some(key.clone())));
    let bytes = house_bytes(&app.whole_house(), "Office.ifcx");
    let mut other = App::default();
    other.new_model("Level 0");
    other.keep_model_history();
    let before = has(&other);
    let _ = other.update(Message::House(HouseMessage::FileRead(Some(("Office.ifcx".into(), bytes)))));
    assert_eq!(has(&other), has(&app));
    assert!(other.house.carried.is_none(), "they are the project's own now");
    // one step takes all of it back
    let _ = other.update(Message::Undo);
    assert_eq!(has(&other), before);
}

#[test]
fn the_sample_shows_the_lines_the_texts_a_dimension_and_the_hatches_of_the_style() {
    let mut app = App::default();
    app.standard.text_styles[0].names = bim_library::Names::same("Remarks");
    let _ = app.house_update(HouseMessage::HatchStandard(Some("nen47".into())));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 4000.0), app.house_pane(app.theme.palette(), Language::English));
    let hatches = format!("Hatches · {}", app.library.hatch_standard().unwrap().name(Lang::En));
    assert!(pane.find("Lines · 1:50").is_ok() && pane.find("Remarks").is_ok() && pane.find("Dimension").is_ok() && pane.find(hatches.as_str()).is_ok());
}

#[test]
fn the_house_style_chosen_for_every_tool_starts_a_project_and_is_let_go() {
    let dir = tempfile::tempdir().unwrap();
    let (root, office) = (dir.path().join("shared"), dir.path().join("office"));
    std::fs::create_dir_all(office.join("logos")).unwrap();
    std::fs::write(office.join("logos/main.png"), include_bytes!("../../../../assets/icons/128x128.png")).unwrap();
    std::fs::write(office.join("brand.yaml"), "brand:\n  name: \"Example Office\"\ncolors:\n  primary: \"#102030\"\nlogos:\n  main: \"logos/main.png\"\n").unwrap();
    let mut app = App::default();
    app.shared_house.root = Some(root.clone());
    app.new_model("Level 0");
    app.keep_model_history();
    assert_eq!(app.house.key, "openaec", "nothing chosen");
    let shown = |app: &App, word: &str| crate::app::test_ui_of(iced::Size::new(340.0, 4000.0), app.house_pane(app.theme.palette(), Language::English)).find(word).is_ok();
    assert!(shown(&app, "Choose a folder…") && !shown(&app, "Stop using"));
    // the folder chosen here is the style of the project, in one step, and the choice of every tool
    let _ = app.update(Message::House(HouseMessage::Shared(Some(office.clone()))));
    assert_eq!((app.house.key.as_str(), app.house.company.name.as_str(), app.house.colour("primary")), ("example-office", "Example Office", Some([0x10, 0x20, 0x30])));
    assert!(app.house.logo.as_deref().is_some_and(|logo| logo.starts_with("data:image/png")));
    let choice: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("actief.json")).unwrap()).unwrap();
    assert_eq!(choice["dir"].as_str().map(std::path::PathBuf::from), Some(office.clone()));
    let _ = app.update(Message::Undo);
    assert_eq!(app.house.key, "openaec");
    // a new project has it as the office's folder says it now
    std::fs::write(office.join("brand.yaml"), "brand:\n  name: \"Example Office\"\ncolors:\n  primary: \"#405060\"\n").unwrap();
    let _ = app.update(Message::NewModel("Ground"));
    assert_eq!((app.house.key.as_str(), app.house.colour("primary")), ("example-office", Some([0x40, 0x50, 0x60])));
    // let go, the next one starts with the suite's own, and the folder is still there
    let _ = app.update(Message::House(HouseMessage::LeaveShared));
    let _ = app.update(Message::NewModel("Ground"));
    assert!(app.house.key == "openaec" && !root.join("actief.json").exists() && office.join("brand.yaml").is_file());
    // a folder without a style is refused, and changes nothing
    let _ = app.update(Message::House(HouseMessage::Shared(Some(root.clone()))));
    assert!(app.house_view.refused.is_some() && app.house.key == "openaec");
}
