#![allow(dead_code)]
use suite_library::standards::*;
use crate::app::ext::*;
use suite_library::{Category};
use crate::app::{App};
use bim_library::drawing::{self, Discipline, Origin, View};
use bim_library::{Lang};
use openaec_ui::Language;
use serde_json::Value;



#[test]
fn a_kind_of_drawing_is_set_field_by_field() {
    let mut app = App::default();
    let plan = Setting::Kind("floor-plan".into());
    let _ = app.standard_update(StandardMessage::Pick(plan.clone()));
    // a name is taken as it is typed, in the language it is shown in
    let _ = app.standard_update(StandardMessage::Typed(Field::Name, "plattegrond BWK".into(), Lang::Nl));
    assert_eq!(app.standard.kind("floor-plan").unwrap().names.nl, "plattegrond BWK");
    assert_eq!(app.standard.kind("floor-plan").unwrap().names.en, "floor plan");
    // its usual scale is picked; a scale it is drawn at goes on and off
    let _ = app.standard_update(StandardMessage::Set(Field::Scale, "100".into()));
    assert_eq!(app.standard.kind("floor-plan").unwrap().scales, [100, 50]);
    let _ = app.standard_update(StandardMessage::Scale(200));
    let _ = app.standard_update(StandardMessage::Scale(50));
    assert_eq!(app.standard.kind("floor-plan").unwrap().scales, [100, 200]);
    // its pens, its view and its discipline are picked from the standard's own
    let _ = app.standard_update(StandardMessage::Set(Field::Cut, "0.7".into()));
    let _ = app.standard_update(StandardMessage::Set(Field::View, "ceiling-plan".into()));
    let _ = app.standard_update(StandardMessage::Set(Field::Discipline, "CON".into()));
    let _ = app.standard_update(StandardMessage::Hatched(false));
    let kind = app.standard.kind("floor-plan").unwrap();
    assert_eq!((kind.cut.as_str(), kind.view, kind.discipline, kind.hatched), ("0.7", View::CeilingPlan, Discipline::Structure, false));
    assert!(app.standard_view.refused.is_none());
    // what does not fit the standard is refused, and the standard stays as it was
    let _ = app.standard_update(StandardMessage::Set(Field::Cut, "3".into()));
    assert!(app.standard_view.refused.is_some());
    assert_eq!(app.standard.kind("floor-plan").unwrap().cut, "0.7");
    let _ = app.standard_update(StandardMessage::Scale(100));
    let _ = app.standard_update(StandardMessage::Scale(200));
    assert_eq!(app.standard.kind("floor-plan").unwrap().scales.len(), 1, "its last scale stays");
    assert_eq!(app.standard.check(), Ok(()));
}

#[test]
fn a_pen_and_a_line_style_wait_for_enter() {
    let mut app = App::default();
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.25".into())));
    // half typed, a width is no number yet: nothing changes until Enter
    let _ = app.standard_update(StandardMessage::Typed(Field::Width, "0,".into(), Lang::Nl));
    assert_eq!(app.standard.pen("0.25").unwrap().width, 0.25);
    let _ = app.standard_update(StandardMessage::Typed(Field::Width, "0,3".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    let pen = app.standard.pen("0.25").unwrap();
    assert_eq!((pen.width, pen.names.nl.as_str()), (0.3, "0.3 mm"));
    assert!(app.standard_view.draft.is_none());
    // a width of nothing is refused and stays in its field
    let _ = app.standard_update(StandardMessage::Typed(Field::Width, "0".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert!(app.standard_view.refused.is_some() && app.standard_view.draft.is_some());
    assert_eq!(app.standard.pen("0.25").unwrap().width, 0.3);
    // a line style: dashes with their gaps; a dash alone is refused
    let _ = app.standard_update(StandardMessage::Pick(Setting::LinePattern("dashed".into())));
    let _ = app.standard_update(StandardMessage::Typed(Field::Dashes, "6 3".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert_eq!(app.standard.line_pattern("dashed").unwrap().dashes, [6.0, 3.0]);
    let _ = app.standard_update(StandardMessage::Typed(Field::Dashes, "6".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert_eq!(app.standard.line_pattern("dashed").unwrap().dashes, [6.0, 3.0]);
    let _ = app.standard_update(StandardMessage::Pick(Setting::TextStyle("2.5".into())));
    let _ = app.standard_update(StandardMessage::Typed(Field::Height, "3".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert_eq!(app.standard.text_style("2.5").unwrap().height, 3.0);
}

#[test]
fn a_kind_of_ones_own_is_added_and_removed_and_the_standard_goes_with_the_project() {
    let mut app = App::default();
    let kinds = app.standard.kinds.len();
    let _ = app.standard_update(StandardMessage::AddKind);
    let Some(Setting::Kind(key)) = app.standard_view.picked.clone() else { panic!("the new kind is picked") };
    assert_eq!((app.standard.kinds.len(), app.standard.kind(&key).map(|k| k.origin)), (kinds + 1, Some(Origin::Own)));
    let _ = app.standard_update(StandardMessage::Typed(Field::Code, "KZS".into(), Lang::Nl));
    assert_eq!(app.standard.check(), Ok(()));
    // the standard's nodes among a file's nodes come back as the project's standard
    let mut nodes = vec![serde_json::json!({"path": "wall", "attributes": {"bsi::ifc::class": {"code": "IfcWall"}}})];
    nodes.extend(drawing::nodes(&app.standard));
    let held = drawing::held(&nodes).expect("the file holds a standard");
    assert_eq!(held.len(), nodes.len() - 1);
    let mut other = App::default();
    other.adopt_standard(&Value::Array(held));
    assert_eq!(other.standard, app.standard);
    assert_eq!(other.standard.kind(&key).map(|k| k.code.as_str()), Some("KZS"));
    // a file without one leaves the project's standard alone
    assert!(drawing::held(&nodes[..1]).is_none());
    let _ = app.standard_update(StandardMessage::Remove);
    assert_eq!((app.standard.kinds.len(), app.standard_view.picked.is_none()), (kinds, true));
}

#[test]
fn settings_are_added_and_removed_unless_a_kind_uses_them() {
    let mut app = App::default();
    // a scale more, typed with or without "1:"; it takes its place in the order
    let _ = app.standard_update(StandardMessage::ScaleTyped("1:25".into()));
    let _ = app.standard_update(StandardMessage::AddScale);
    assert_eq!(app.standard.scales, [1, 2, 5, 10, 20, 25, 50, 100, 200, 500, 1000]);
    assert_eq!(app.standard_view.picked, Some(Setting::Scale(25)));
    let _ = app.standard_update(StandardMessage::ScaleTyped("25".into()));
    let _ = app.standard_update(StandardMessage::AddScale);
    assert!(app.standard_view.refused.is_some(), "it is there already");
    // no kind is drawn at it: it can go again; 1:50 cannot, floor plans are drawn at it
    let _ = app.standard_update(StandardMessage::Pick(Setting::Scale(25)));
    let _ = app.standard_update(StandardMessage::Remove);
    assert!(!app.standard.scales.contains(&25) && app.standard_view.picked.is_none());
    let _ = app.standard_update(StandardMessage::Pick(Setting::Scale(50)));
    let _ = app.standard_update(StandardMessage::Remove);
    assert!(app.standard.scales.contains(&50) && app.standard_view.refused.is_some());
    // a line style, a pen and a text style more: each is picked, to be set
    let (styles, pens, texts) = (app.standard.line_patterns.len(), app.standard.pens.len(), app.standard.text_styles.len());
    let _ = app.standard_update(StandardMessage::Add(Part::LinePattern));
    assert_eq!(app.standard_view.picked, Some(Setting::LinePattern("pattern-1".into())));
    let _ = app.standard_update(StandardMessage::Typed(Field::Name, "erfgrens".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Add(Part::Pen));
    let _ = app.standard_update(StandardMessage::Typed(Field::Width, "1.4".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    let _ = app.standard_update(StandardMessage::Add(Part::TextStyle));
    assert_eq!((app.standard.line_patterns.len(), app.standard.pens.len(), app.standard.text_styles.len()), (styles + 1, pens + 1, texts + 1));
    assert_eq!((app.standard.line_pattern("pattern-1").unwrap().names.nl.as_str(), app.standard.pen("pen-1").unwrap().width), ("erfgrens", 1.4));
    assert_eq!(app.standard.check(), Ok(()));
    // the new pen goes again; the pen floor plans are cut with does not
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("pen-1".into())));
    let _ = app.standard_update(StandardMessage::Remove);
    assert_eq!(app.standard.pens.len(), pens);
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.5".into())));
    let _ = app.standard_update(StandardMessage::Remove);
    assert!(app.standard.pen("0.5").is_some() && app.standard_view.refused.is_some());
}

#[test]
fn a_line_style_is_a_pen_a_pattern_and_a_colour_and_a_pen_has_widths_at_scales() {
    let mut app = App::default();
    let _ = app.standard_update(StandardMessage::Pick(Setting::LineStyle("hidden".into())));
    let _ = app.standard_update(StandardMessage::Set(Field::Pen, "0.25".into()));
    let _ = app.standard_update(StandardMessage::Set(Field::Pattern, "dotted".into()));
    let _ = app.standard_update(StandardMessage::Typed(Field::Colour, "#ff00".into(), Lang::Nl));
    assert!(app.standard.line_style("hidden").unwrap().colour.is_none(), "half typed, a colour waits for Enter");
    let _ = app.standard_update(StandardMessage::Typed(Field::Colour, "#ff0000".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    let style = app.standard.line_style("hidden").unwrap();
    assert_eq!((style.pen.as_str(), style.pattern.as_str(), style.colour), ("0.25", "dotted", Some([255, 0, 0])));
    assert_eq!(app.standard.drawn("hidden", 50).map(|d| (d.width, d.dashes.len(), d.colour)), Some((0.25, 2, Some([255, 0, 0]))));
    // nothing typed is no colour of its own; what is no colour is refused
    let _ = app.standard_update(StandardMessage::Typed(Field::Colour, "red".into(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert!(app.standard_view.refused.is_some() && app.standard.line_style("hidden").unwrap().colour.is_some());
    let _ = app.standard_update(StandardMessage::Typed(Field::Colour, String::new(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert!(app.standard_view.refused.is_none() && app.standard.line_style("hidden").unwrap().colour.is_none());
    // a pen the standard does not have is refused
    let _ = app.standard_update(StandardMessage::Set(Field::Pen, "3".into()));
    assert!(app.standard_view.refused.is_some());
    assert_eq!(app.standard.line_style("hidden").unwrap().pen, "0.25");
    // one more: drawn with the first pen and pattern until they are picked, named as typed
    let styles = app.standard.line_styles.len();
    let _ = app.standard_update(StandardMessage::Add(Part::LineStyle));
    assert_eq!(app.standard_view.picked, Some(Setting::LineStyle("line-1".into())));
    let _ = app.standard_update(StandardMessage::Typed(Field::Name, "brandscheiding".into(), Lang::Nl));
    let made = app.standard.line_style("line-1").unwrap();
    assert_eq!((made.names.nl.as_str(), made.pen.as_str(), made.pattern.as_str()), ("brandscheiding", "0.13", "continuous"));
    assert_eq!(app.standard.check(), Ok(()));
    let _ = app.standard_update(StandardMessage::Remove);
    assert_eq!(app.standard.line_styles.len(), styles);
    // a pattern and a pen a line style is drawn with stay
    let _ = app.standard_update(StandardMessage::Pick(Setting::LinePattern("long-double-short".into())));
    let _ = app.standard_update(StandardMessage::Remove);
    assert!(app.standard.line_pattern("long-double-short").is_some() && app.standard_view.refused.is_some());
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.13".into())));
    let _ = app.standard_update(StandardMessage::Remove);
    assert!(app.standard.pen("0.13").is_some() && app.standard_view.refused.is_some());
    // no kind and no style uses the widest pen: it goes
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("2".into())));
    let _ = app.standard_update(StandardMessage::Remove);
    assert!(app.standard.pen("2").is_none());
    // a pen's widths at scales, typed with or without "1:"
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.5".into())));
    let _ = app.standard_update(StandardMessage::Typed(Field::Scaled, "1:100=0,35 200=0.25".into(), Lang::Nl));
    assert!(app.standard.pen("0.5").unwrap().at.is_empty());
    let _ = app.standard_update(StandardMessage::Done);
    let pen = app.standard.pen("0.5").unwrap();
    assert_eq!((pen.width_at(50), pen.width_at(100), pen.width_at(200), pen.width_at(500)), (0.35, 0.35, 0.25, 0.25));
    assert_eq!(scaled_text(&pen.at), "100=0.35 200=0.25");
    for bad in ["100", "x=0.3", "100=0"] {
        let _ = app.standard_update(StandardMessage::Typed(Field::Scaled, bad.into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert!(app.standard_view.refused.is_some(), "{bad}");
    }
    assert_eq!(app.standard.pen("0.5").unwrap().at.len(), 2);
    let _ = app.standard_update(StandardMessage::Typed(Field::Scaled, String::new(), Lang::Nl));
    let _ = app.standard_update(StandardMessage::Done);
    assert!(app.standard.pen("0.5").unwrap().at.is_empty());
}

#[test]
fn autocad_linetypes_are_read_into_the_line_patterns() {
    let mut app = App::default();
    let patterns = app.standard.line_patterns.len();
    let lin = "*CENTER,Center ____ _ ____\nA,31.75,-6.35,6.35,-6.35\n*HIDDEN,Hidden __ __ __\nA,6.35,-3.175\n*DASHED,Dashed __ __\nA,12.7,-6.35\n";
    // none picked: nothing happens
    let _ = app.standard_update(StandardMessage::LinRead(None));
    assert_eq!(app.standard.line_patterns.len(), patterns);
    // the ones the standard does not have yet come in; "dashed" it has
    let _ = app.standard_update(StandardMessage::LinRead(Some(Ok(lin.to_string()))));
    assert_eq!((app.standard.line_patterns.len(), app.standard_view.lin.as_deref()), (patterns + 2, Some("2")));
    assert_eq!(app.standard.line_pattern("hidden").map(|p| p.dashes.clone()), Some(vec![25.4, 12.7]));
    assert_eq!(app.standard.line_pattern("dashed").unwrap().dashes, [12.0, 3.0]);
    assert_eq!(app.standard.check(), Ok(()));
    // read again, none is new
    let _ = app.standard_update(StandardMessage::LinRead(Some(Ok(lin.to_string()))));
    assert_eq!((app.standard.line_patterns.len(), app.standard_view.lin.as_deref()), (patterns + 2, Some("0")));
    // a file that could not be read says why; a file written says its name
    let _ = app.standard_update(StandardMessage::LinRead(Some(Err("no text".into()))));
    assert_eq!(app.standard_view.refused.as_deref(), Some("no text"));
    let _ = app.standard_update(StandardMessage::LinSaved(Some(Ok("office.lin".into()))));
    assert_eq!((app.standard_view.refused.as_deref(), app.standard_view.lin.as_deref()), (None, Some("office.lin")));
    // a picked pattern's pane says what came of the file
    let _ = app.standard_update(StandardMessage::Pick(Setting::LinePattern("center".into())));
    let _ = app.standard_update(StandardMessage::LinSaved(Some(Ok("office.lin".into()))));
    let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
    assert!(pane.find("Dashes and gaps").is_ok() && pane.find("AutoCAD linetypes: office.lin").is_ok());
}

#[test]
fn the_page_lists_the_line_styles_and_the_pane_shows_their_fields() {
    let mut app = App::default();
    use suite_library::{Country, LibrariesMessage};
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
    let _ = app.libraries_update(LibrariesMessage::Category(Category::LineStyles));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 1200.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("Line styles").is_ok() && page.find("hidden line").is_ok() && page.find("0.18 mm · dashed · Kinds of drawing: 21").is_ok() && page.find("0.5 mm · continuous · Kinds of drawing: 0").is_ok() && page.find("+ Line style").is_ok());
    }
    let _ = app.libraries_update(LibrariesMessage::Category(Category::LinePatterns));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 1600.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("long-dashed short-dashed").is_ok() && page.find("Read AutoCAD linetypes (.lin)").is_ok() && page.find("Save as AutoCAD linetypes (.lin)").is_ok());
    }
    let _ = app.standard_update(StandardMessage::Pick(Setting::LineStyle("centre".into())));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
        assert!(pane.find("centre line").is_ok() && pane.find("Line weight").is_ok() && pane.find("Line pattern").is_ok() && pane.find("Colour").is_ok());
    }
    let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.5".into())));
    let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
    assert!(pane.find("At a scale").is_ok());
}

#[test]
fn the_page_lists_the_kinds_and_the_pane_shows_the_fields_of_the_picked_one() {
    let mut app = App::default();
    use suite_library::{Country, LibrariesMessage};
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
    {
        // the Netherlands shows its kinds of drawing first, a tile each, and one to make another
        let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 1800.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("Kinds of drawing").is_ok() && page.find("Country · Netherlands · 21").is_ok() && page.find("pile plan").is_ok());
        assert!(page.find("PLG · CON · 1:100").is_ok() && page.find("+ Kind of drawing").is_ok() && page.find("First sheet: 300").is_ok());
    }
    let _ = app.libraries_update(LibrariesMessage::Category(Category::LinePatterns));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 900.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("Line patterns").is_ok() && page.find("long-dashed dotted").is_ok() && page.find("+ Line pattern").is_ok());
    }
    let _ = app.libraries_update(LibrariesMessage::Category(Category::Scales));
    {
        let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 900.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("Scale 1:50").is_ok() && page.find("A scale more: 1:25").is_ok());
    }
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Pick a kind of drawing or a setting on the page to set it up.").is_ok());
    }
    let _ = app.standard_update(StandardMessage::Pick(Setting::Kind("pile-plan".into())));
    let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
    assert!(pane.find("Drawn at").is_ok() && pane.find("from the template").is_ok());
}
