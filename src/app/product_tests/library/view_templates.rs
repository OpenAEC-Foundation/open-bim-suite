#![allow(dead_code)]
use suite_library::view_templates::*;
use crate::app::ext::*;
use crate::app::{App};
use bim_library::annotate::Described;
use bim_library::template::{Detail, Phase};
use openaec_ui::Language;


#[test]
fn the_page_shows_the_view_templates_and_the_pane_the_picked_one() {
    let mut app = App::default();
    let p = app.theme.palette();
    assert_eq!(app.view_template_tiles(p, Language::English, &app.library).len(), 45);
    app.view_template_update(ViewTemplateMessage::Pick("floor-plan-ov-100".into()));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.view_template_pane(p, Language::English, &app.library));
    assert!(pane.find("floor plan OV 1:100").is_ok() && pane.find("Phase: building permit (OV)").is_ok() && pane.find("Dimensions: yes · Levels: yes").is_ok());
    assert!(pane.find("Drawing set: architectural floor plan 1:100").is_ok() && pane.find("Preview: how elements are drawn").is_ok());
    assert!(pane.find("IfcDuctSegment: not shown").is_ok() && pane.find("IfcWall: one hatch · hatched").is_ok());
}

#[test]
fn a_change_of_a_template_shows_in_the_sample_building_beside_it() {
    use bim_library::drawing::View;
    use bim_library::template::Look;
    let app = App::default();
    let samples = |template: &bim_library::template::ViewTemplate| {
        let on = template.on.as_deref().map_or(Vec::new(), |on| app.library.template_pile(on));
        app.template_samples(&std::iter::once(template).chain(on).collect::<Vec<_>>())
    };
    // a floor plan is drawn for a floor plan's template, at its scale, with its walls hatched
    let mut template = app.library.template_known("floor-plan-do-50").or_else(|| app.library.template_known("floor-plan-ov-100")).expect("a template of floor plans").clone();
    let first = samples(&template);
    let [plan] = &first[..] else { panic!("{} samples", first.len()) };
    assert_eq!((plan.view, plan.scale), (View::Plan, f64::from(template.scale)));
    assert!(!plan.cut.segments.is_empty() || !plan.cut.inked.is_empty());
    assert!(plan.cut.fills.iter().any(|fill| fill.look.is_some()));
    // the walls taken out: nothing of them is left
    let walls = |sample: &crate::app::drawings::template_sample::Sample| sample.cut.fills.len();
    let before = walls(plan);
    template.add_rule(bim_library::Names::same("no walls"));
    let rule = template.rules.last_mut().expect("the rule added");
    rule.filter.classes = vec!["IfcWall".into()];
    rule.look = Look { hidden: true, ..Look::default() };
    let key = rule.key.clone();
    while template.rules.first().is_some_and(|first| first.key != key) {
        template.move_rule(&key, true);
    }
    let without = samples(&template);
    assert!(walls(&without[0]) < before, "{} of {before}", walls(&without[0]));
    // in halftone instead: drawn, but faint
    template.rules[0].look = Look { faint: true, ..Look::default() };
    let faint = samples(&template);
    assert!(faint[0].cut.fills.iter().any(|fill| fill.faint) || !faint[0].cut.faint_segments.is_empty());
    // one for every kind of drawing shows both
    let general = app.library.template_known("general").expect("the general template").clone();
    assert_eq!(samples(&general).iter().map(|s| s.view).collect::<Vec<_>>(), [View::Plan, View::Section]);
}

#[test]
fn a_template_of_the_project_is_changed_and_one_of_a_library_is_copied() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let p = app.theme.palette();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "floor-plan-do-100".to_string();
    app.view_template_update(ViewTemplateMessage::Pick(key.clone()));
    let of = |app: &App, key: &str| app.library.view_template(key).cloned().expect("the template");
    let wall = |app: &App, key: &str| look_line(&of(app, key).look(&Described { class: "IfcWall".into(), ..Described::default() }), l);
    assert_eq!(wall(&app, &key), "one hatch · hatched");
    // its name, scale and phase; what is no scale changes nothing
    app.view_template_update(ViewTemplateMessage::Typed(Field::Name, " Plan of the office ".into()));
    app.view_template_update(ViewTemplateMessage::Typed(Field::Scale, "1:50".into()));
    app.view_template_update(ViewTemplateMessage::Typed(Field::Scale, "".into()));
    app.view_template_update(ViewTemplateMessage::Phase(Phase::Technical));
    assert_eq!((of(&app, &key).name(bim_library::Lang::En), of(&app, &key).scale, of(&app, &key).phase), ("Plan of the office", 50, Phase::Technical));
    assert_eq!((scale_of("20"), scale_of("1: 5"), scale_of("0"), scale_of("x")), (Some(20), Some(5), None, None));
    // what no rule takes: its detail and its hatching, seen in the sample wall at once
    app.view_template_update(ViewTemplateMessage::Detail(None, Some(Detail::Layers)));
    app.view_template_update(ViewTemplateMessage::Set(Flag::Hatched, false));
    assert_eq!((wall(&app, &key), of(&app, &key).level()), ("layers · not hatched".to_string(), bim_library::detail::Detail::D350));
    app.view_template_update(ViewTemplateMessage::Detail(None, Some(Detail::Outline)));
    assert_eq!(of(&app, &key).level(), bim_library::detail::Detail::D200);
    // dimensions, levels and the drawing set; a set the project lacks is not named
    app.view_template_update(ViewTemplateMessage::Set(Flag::Dimensions, false));
    app.view_template_update(ViewTemplateMessage::DrawingSet(Some("architectural-plan-50".into())));
    app.view_template_update(ViewTemplateMessage::DrawingSet(Some("no-such-set".into())));
    assert_eq!((of(&app, &key).dimensions, of(&app, &key).levels, of(&app, &key).drawing_set.as_deref()), (false, true, Some("architectural-plan-50")));
    // a rule: hidden, faint, its detail, its place, taken away
    let rules = |app: &App| of(app, &key).rules.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
    assert_eq!(rules(&app), ["furnishing", "services", "grids", "openings", "parts", "fixings"]);
    app.view_template_update(ViewTemplateMessage::Set(Flag::Shown("furnishing".into()), false));
    app.view_template_update(ViewTemplateMessage::Set(Flag::Faint("grids".into()), true));
    app.view_template_update(ViewTemplateMessage::Detail(Some("openings".into()), Some(Detail::Outline)));
    app.view_template_update(ViewTemplateMessage::Move("parts".into(), true));
    app.view_template_update(ViewTemplateMessage::RuleRemove("services".into()));
    assert_eq!(rules(&app), ["furnishing", "grids", "parts", "openings", "fixings"]);
    let t = of(&app, &key);
    assert_eq!((t.rules[0].look.hidden, t.rules[1].look.faint, t.rules[3].look.detail), (true, true, Some(Detail::Outline)));
    assert!(t.check().is_ok());
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), app.view_template_pane(p, l, &app.library));
        assert!(pane.find("Sample building, as this template draws it").is_ok() && pane.find("Remove the drawing template").is_ok() && pane.find("hatched where cut").is_ok() && pane.find("Copy to the project").is_err());
    }
    // a template of another library is not changed there, and is taken as a copy
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    let general = suite_library::general();
    app.view_template_update(ViewTemplateMessage::Pick("section-do-100".into()));
    app.view_template_update(ViewTemplateMessage::Set(Flag::Dimensions, false));
    assert_eq!(app.library.view_template("section-do-100"), general.view_template("section-do-100"));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), app.view_template_pane(p, l, general));
        assert!(pane.find("Copy to the project").is_ok() && pane.find("Remove the drawing template").is_err());
    }
    app.view_template_update(ViewTemplateMessage::Copy("section-do-100".into()));
    assert_eq!((app.libraries.source, app.view_template_view.picked.as_deref(), app.library.view_templates.len()), (Source::Project, Some("section-do-100-2"), 46));
    app.view_template_update(ViewTemplateMessage::Remove);
    assert_eq!((app.library.view_templates.len(), app.view_template_view.picked.clone()), (45, None));
}

#[test]
fn a_rule_is_added_to_a_template_of_the_project_and_its_classes_typed() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "floor-plan-do-100".to_string();
    app.view_template_update(ViewTemplateMessage::Pick(key.clone()));
    let of = |app: &App| app.library.view_template(&key).cloned().unwrap();
    app.view_template_update(ViewTemplateMessage::RuleAdd);
    assert_eq!((of(&app).rules.len(), of(&app).rules[6].key.as_str()), (7, "rule-1"));
    // its classes, typed between commas: what is typed stays in the field
    app.view_template_update(ViewTemplateMessage::Classes("rule-1".into(), "IfcStair, IfcRailing, ".into()));
    assert_eq!((of(&app).rules[6].filter.classes.clone(), app.view_template_view.classes.clone()), (vec!["IfcStair".to_string(), "IfcRailing".to_string()], Some(("rule-1".to_string(), "IfcStair, IfcRailing, ".to_string()))));
    app.view_template_update(ViewTemplateMessage::Set(Flag::Faint("rule-1".into()), true));
    let stair = of(&app).look(&Described { class: "IfcStair".into(), ..Described::default() });
    let wall = of(&app).look(&Described { class: "IfcWall".into(), ..Described::default() });
    assert!(stair.faint && !wall.faint && of(&app).check().is_ok());
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.view_template_pane(app.theme.palette(), l, &app.library));
    assert!(pane.find("+ Rule").is_ok() && pane.find("7. new rule").is_ok());
}

#[test]
fn a_rule_has_pens_for_what_is_cut_and_what_is_seen_and_a_colour() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "floor-plan-do-100".to_string();
    app.view_template_update(ViewTemplateMessage::Pick(key.clone()));
    let of = |app: &App| app.library.view_template(&key).cloned().unwrap();
    let (heavy, light) = (app.standard.pens[0].key.clone(), app.standard.pens[1].key.clone());
    let look = |app: &App| of(app).rules[3].look.clone();
    let rule = of(&app).rules[3].key.clone();
    // a pen of the drawing standard for what is cut, one for what is seen
    app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Cut, Some(heavy.clone())));
    app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Beyond, Some(light.clone())));
    assert_eq!((look(&app).cut, look(&app).beyond), (Some(heavy.clone()), Some(light)));
    // a pen the standard does not have is not taken; none gives the choice back to the kind of drawing
    app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Cut, Some("no-such-pen".into())));
    assert_eq!(look(&app).cut, Some(heavy));
    app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Cut, None));
    assert_eq!(look(&app).cut, None);
    // a colour typed as six hexadecimal digits: taken once it is one, and kept as typed until then; empty takes it away
    // what it takes: elements with a property
    let asked = |app: &App| of(app).rules[3].filter.property.clone();
    for (typed, property) in [("Diameter = 16", Some(("Diameter", "16"))), ("Diameter", Some(("Diameter", ""))), (" ", None)] {
        app.view_template_update(ViewTemplateMessage::Property(rule.clone(), typed.into()));
        assert_eq!(asked(&app), property.map(|(k, v)| (k.to_string(), v.to_string())));
    }
    app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "#b9".into()));
    assert_eq!((look(&app).colour, app.view_template_view.colour.clone()), (None, Some((rule.clone(), "#b9".to_string()))));
    app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "#b9b9b9".into()));
    assert_eq!(look(&app).colour, Some([0xb9, 0xb9, 0xb9]));
    app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "".into()));
    assert_eq!(look(&app).colour, None);
    app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "#336699".into()));
    // what the template draws follows, and the pane says so
    let class = of(&app).rules[3].filter.classes[0].clone();
    let drawn = of(&app).look(&Described { class, ..Described::default() });
    assert_eq!(drawn.colour, Some([0x33, 0x66, 0x99]));
    assert!(of(&app).check().is_ok());
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 3000.0), app.view_template_pane(app.theme.palette(), Language::English, &app.library));
    assert!(pane.find("Pen when cut").is_ok() && pane.find("Pen when seen").is_ok() && pane.find("Colour").is_ok());
}
