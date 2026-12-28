#![allow(dead_code)]
use suite_library::drawing_sets::*;
use crate::app::ext::*;
use crate::app::{App};
use bim_library::annotate::{Described, Frame, Gives, LabelField, Measure, Place};
use openaec_ui::Language;


use bim_library::Lang;

#[test]
fn the_page_shows_the_drawing_sets_and_the_pane_the_picked_one() {
    let mut app = App::default();
    let p = app.theme.palette();
    assert_eq!(app.drawing_set_tiles(p, Language::English, &app.library).len(), 5);
    app.drawing_set_update(DrawingSetMessage::Pick("structural-plan-100".into()));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.drawing_set_pane(p, Language::English, &app.library));
    assert!(pane.find("structural plan 1:100").is_ok() && pane.find("Label types").is_ok() && pane.find("Rules, in order").is_ok() && pane.find("Preview: what elements get").is_ok());
    assert!(pane.find("IfcBeam L1: \"L1 HEA 200\"").is_ok());
}

#[test]
fn a_set_of_the_project_is_changed_and_one_of_a_library_is_copied() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let p = app.theme.palette();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "architectural-plan-100".to_string();
    app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
    let set = |app: &App, key: &str| app.library.drawing_set(key).cloned().expect("the set");
    // its name and its scale; what is no scale changes nothing
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Name, " Plan of the office ".into()));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Scale, "1:200".into()));
    assert_eq!((set(&app, &key).name(Lang::En), set(&app, &key).scale), ("Plan of the office", Some(200)));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Scale, "x".into()));
    assert_eq!(set(&app, &key).scale, Some(200));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Scale, "".into()));
    assert_eq!((set(&app, &key).scale, scale_of("50"), scale_of("1: 20"), scale_of("0")), (None, Some(Some(50)), Some(Some(20)), None));
    // which elements a rule takes, typed between commas: what is typed stays in the field
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Classes("wall-codes".into()), "IfcWall, IfcSlab, ".into()));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Codes("wall-codes".into()), "22".into()));
    let rule = set(&app, &key).rules.into_iter().find(|r| r.key == "wall-codes").unwrap();
    assert_eq!((rule.filter.classes, rule.filter.codes), (vec!["IfcWall".to_string(), "IfcSlab".to_string()], vec!["22".to_string()]));
    // what it gives: a dimension, or a label the set has
    let length = GivesChoice { gives: Gives::Dimension { measure: Measure::Length, chain: true }, label: String::new() };
    app.drawing_set_update(DrawingSetMessage::Gives("wall-codes".into(), length.clone()));
    app.drawing_set_update(DrawingSetMessage::Gives("rooms".into(), GivesChoice { gives: Gives::Label { label: "no-such-label".into() }, label: String::new() }));
    let rules = set(&app, &key).rules;
    assert_eq!((rules.iter().find(|r| r.key == "wall-codes").map(|r| r.gives.clone()), rules[0].gives.clone()), (Some(length.gives), Gives::Label { label: "room".into() }));
    // the order, one more and one less
    app.drawing_set_update(DrawingSetMessage::Move("openings".into(), true));
    app.drawing_set_update(DrawingSetMessage::RuleAdd);
    app.drawing_set_update(DrawingSetMessage::RuleRemove("wall-lengths".into()));
    assert_eq!(set(&app, &key).rules.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["openings", "rooms", "wall-codes", "external-walls", "rule-1"]);
    assert!(set(&app, &key).check().is_ok());
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.drawing_set_pane(p, l, &app.library));
        assert!(pane.find("+ Rule").is_ok() && pane.find("Remove the drawing set").is_ok() && pane.find("Scale (empty: every scale)").is_ok() && pane.find("Copy to the project").is_err());
        assert!(pane.find("Give back to a library…").is_ok());
        assert!(pane.find("5. new rule (off)").is_ok());
    }
    // a set of another library is not changed there, and is taken as a copy
    let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
    let general = suite_library::general();
    app.drawing_set_update(DrawingSetMessage::Pick("structural-plan-100".into()));
    app.drawing_set_update(DrawingSetMessage::RuleAdd);
    assert_eq!(app.library.drawing_set("structural-plan-100"), general.drawing_set("structural-plan-100"));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.drawing_set_pane(p, l, general));
        assert!(pane.find("Copy to the project").is_ok() && pane.find("+ Rule").is_err() && pane.find("Give back to a library…").is_err());
    }
    app.drawing_set_update(DrawingSetMessage::Copy("structural-plan-100".into()));
    assert_eq!((app.libraries.source, app.drawing_set_view.picked.as_deref()), (Source::Project, Some("structural-plan-100-2")));
    assert_eq!(app.library.drawing_sets.len(), 6);
    // taken away again
    app.drawing_set_update(DrawingSetMessage::Remove);
    assert_eq!((app.library.drawing_sets.len(), app.drawing_set_view.picked.clone()), (5, None));
}

#[test]
fn a_set_is_made_new_in_the_project_and_given_its_kind_of_drawing_a_step_each() {
    use crate::app::Message;
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    app.new_model("0");
    let p = app.theme.palette();
    let _ = app.update(Message::Libraries(LibrariesMessage::Source(Source::Project)));
    let before = app.library.drawing_sets.len();
    assert!(crate::app::test_ui_of(iced::Size::new(340.0, 400.0), app.drawing_set_pane(p, Language::English, &app.library)).find("+ Drawing set").is_ok());
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::New));
    let key = app.drawing_set_view.picked.clone().expect("the new one is shown");
    let set = app.library.drawing_set(&key).cloned().expect("a set");
    assert_eq!((set.kind.as_str(), set.scale, set.labels.len(), set.rules.len()), ("floor-plan", None, 1, 0));
    assert!(set.check().is_ok());
    let kind = |app: &App| app.library.drawing_set(&key).map(|s| s.kind.clone());
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::Kind("no-such-kind".into())));
    assert_eq!(kind(&app).as_deref(), Some("floor-plan"));
    // for elevations: offered on sections and elevations, and no more on plans
    assert!(!app.annotates_sections(app.library.drawing_set(&key).unwrap()));
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::Kind("elevation".into())));
    assert_eq!(kind(&app).as_deref(), Some("elevation"));
    assert!(app.annotates_sections(app.library.drawing_set(&key).unwrap()));
    // another has a name and a key of its own, and the kind of the one it was made beside
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::New));
    let second = app.library.drawing_sets.last().unwrap().clone();
    assert!(second.key != key && second.names != set.names && second.kind == "elevation");
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert_eq!(kind(&app).as_deref(), Some("floor-plan"));
    let _ = app.update(Message::Undo);
    assert_eq!((app.library.drawing_sets.len(), kind(&app)), (before, None));
}

#[test]
fn the_sample_building_beside_a_set_is_annotated_by_its_rules() {
    let app = App::default();
    let drawn = |set: &bim_library::annotate::DrawingSet| app.annotated_sample(set).expect("a drawing");
    let says = |of: &crate::drawing2d::Drawing2d, part: &str| of.texts.iter().filter(|t| t.text.contains(part)).count();
    // a floor plan: its rooms and its door by their labels, its walls measured
    let mut plan = app.library.drawing_set("architectural-plan-100").unwrap().clone();
    let first = drawn(&plan);
    assert!(says(&first, "Door") == 1 && says(&first, "m²") == 2, "{:?}", first.texts);
    assert!(!first.dimensions.is_empty() && !first.lines.is_empty());
    assert_eq!(first.space, crate::drawing2d::Space::Model { scale: 100.0 });
    // it follows the rules at once
    plan.rules.iter_mut().filter(|r| r.key == "openings" || r.key == "wall-lengths").for_each(|r| r.off = true);
    let second = drawn(&plan);
    assert_eq!(says(&second, "Door"), 0);
    assert!(second.dimensions.len() < first.dimensions.len());
    // a structural plan says the profile of its beam, a section has the marks of its levels
    let structural = drawn(app.library.drawing_set("structural-plan-100").unwrap());
    assert!(says(&structural, "HEA 200") >= 1, "{:?}", structural.texts);
    let section = drawn(app.library.drawing_set("architectural-section-50").unwrap());
    assert!(!section.dimensions.is_empty() && !section.texts.is_empty());
    // and the pane has it
    let mut app = app;
    app.drawing_set_update(DrawingSetMessage::Pick("architectural-plan-100".into()));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.drawing_set_pane(app.theme.palette(), Language::English, &app.library));
    assert!(pane.find("Sample building, as this drawing set annotates it").is_ok());
}

#[test]
fn a_view_that_follows_a_set_by_itself_is_annotated_anew_when_the_set_changes() {
    use crate::app::Message;
    use crate::document::AnnotateMode;
    use suite_library::{LibrariesMessage, Source};
    let (mut app, plan) = crate::app::product_tests::modeller::dim_refs::dimensioned();
    app.keep_model_history();
    let labels = |app: &App| app.document.view_labels(&plan).len();
    let key = "architectural-plan-100";
    assert!(app.follow_drawing_set(&plan, Some(key), AnnotateMode::Auto));
    app.keep_model_history();
    assert_eq!(labels(&app), 2);
    let _ = app.update(Message::Libraries(LibrariesMessage::Source(Source::Project)));
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::Pick(key.into())));
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::RuleOn("wall-codes".into(), false)));
    assert_eq!(labels(&app), 0);
    let _ = app.update(Message::Undo);
    assert_eq!(labels(&app), 2, "one step takes back the rule and what it did");
    // by hand: it waits until it is asked for
    assert!(app.follow_drawing_set(&plan, Some(key), AnnotateMode::Manual));
    let _ = app.update(Message::DrawingSet(DrawingSetMessage::RuleOn("wall-codes".into(), false)));
    assert_eq!(labels(&app), 2);
}

#[test]
fn a_label_type_of_the_project_is_changed() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let p = app.theme.palette();
    let l = Language::English;
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "structural-plan-100".to_string();
    app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
    let label = |app: &App| app.library.drawing_set(&key).unwrap().label("member").cloned().expect("the member label");
    assert_eq!(label(&app).fields, [LabelField::Name, LabelField::Profile, LabelField::Grade, LabelField::TopOfSteel]);
    // what it reads, typed as words; a word that names no field changes nothing and stays typed
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Fields("member".into()), "profile, \"-\", grade, prop:Finish".into()));
    assert_eq!(label(&app).fields, [LabelField::Profile, LabelField::Text("-".into()), LabelField::Grade, LabelField::Property("Finish".into())]);
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Fields("member".into()), "profile, colour".into()));
    assert_eq!((label(&app).fields.len(), app.drawing_set_view.typing.clone()), (4, Some((Field::Fields("member".into()), "profile, colour".to_string()))));
    // its frame, place, leader and text style; a style the standard lacks is not named
    app.drawing_set_update(DrawingSetMessage::LabelFrame("member".into(), Frame::Rounded));
    app.drawing_set_update(DrawingSetMessage::LabelPlace("member".into(), Place::Below));
    app.drawing_set_update(DrawingSetMessage::LabelLeader("member".into(), true));
    app.drawing_set_update(DrawingSetMessage::LabelStyle("member".into(), "3.5".into()));
    app.drawing_set_update(DrawingSetMessage::LabelStyle("member".into(), "99".into()));
    let member = label(&app);
    assert_eq!((member.frame, member.place, member.leader, member.text_style.as_str()), (Frame::Rounded, Place::Below, true, "3.5"));
    assert!(app.library.drawing_set(&key).unwrap().check().is_ok());
    // what a beam gets follows at once
    let beam = Described { class: "IfcBeam".into(), name: "L1".into(), props: vec![("Profile".into(), "HEA 200".into()), ("Grade".into(), "S355".into())], ..Described::default() };
    assert_eq!(app.library.drawing_set(&key).unwrap().annotate(&beam).label.map(|l| l.1).as_deref(), Some("HEA 200 -S355"));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.drawing_set_pane(p, l, &app.library));
    assert!(pane.find("leader").is_ok());
}

#[test]
fn a_rule_asks_a_type_and_a_property_and_a_label_type_is_added_and_taken_away() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "structural-plan-100".to_string();
    app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
    let set = |app: &App| app.library.drawing_set(&key).unwrap().clone();
    let beam = |type_name: &str, steel: &str| Described { class: "IfcBeam".into(), name: "L1".into(), type_name: type_name.into(), props: vec![("Finish".into(), steel.into())], ..Described::default() };
    app.drawing_set_update(DrawingSetMessage::Typed(Field::TypePart("beams".into()), "hea".into()));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Property("beams".into()), "Finish = zinc".into()));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::RuleName("beams".into()), "coated beams".into()));
    let gets = |app: &App, beam: &Described| set(app).annotate(beam).label.is_some();
    assert!(gets(&app, &beam("HEA 200", "Zinc")));
    assert!(!gets(&app, &beam("IPE 200", "Zinc")) && !gets(&app, &beam("HEA 200", "none")));
    assert_eq!(set(&app).rules.iter().find(|r| r.key == "beams").unwrap().names.get(bim_library::Lang::En), "coated beams");
    // a label type more; one a rule gives stays, one no rule gives goes
    app.drawing_set_update(DrawingSetMessage::LabelAdd);
    app.drawing_set_update(DrawingSetMessage::Typed(Field::LabelName("label-1".into()), "coating".into()));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Fields("label-1".into()), "name, prop:Finish".into()));
    app.drawing_set_update(DrawingSetMessage::Typed(Field::Separator("label-1".into()), " / ".into()));
    app.drawing_set_update(DrawingSetMessage::Gives("beams".into(), GivesChoice { gives: Gives::Label { label: "label-1".into() }, label: String::new() }));
    assert_eq!(set(&app).annotate(&beam("HEA 200", "Zinc")).label.map(|l| l.1).as_deref(), Some("L1 / Zinc"));
    app.drawing_set_update(DrawingSetMessage::LabelRemove("label-1".into()));
    assert!(set(&app).label("label-1").is_some() && set(&app).check().is_ok());
    app.drawing_set_update(DrawingSetMessage::Gives("beams".into(), GivesChoice { gives: Gives::Label { label: "member".into() }, label: String::new() }));
    app.drawing_set_update(DrawingSetMessage::LabelRemove("label-1".into()));
    assert!(set(&app).label("label-1").is_none() && set(&app).check().is_ok());
}

#[test]
fn a_rule_added_in_the_editor_is_off_until_it_is_turned_on() {
    use suite_library::{LibrariesMessage, Source};
    let mut app = App::default();
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let key = "structural-plan-100".to_string();
    app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
    let wall = Described { class: "IfcWall".into(), name: "W1".into(), ..Described::default() };
    let label = |app: &App| app.library.drawing_set(&key).unwrap().annotate(&wall).label;
    app.drawing_set_update(DrawingSetMessage::RuleAdd);
    assert_eq!(label(&app), None, "an added rule gives no wall a label yet");
    app.drawing_set_update(DrawingSetMessage::RuleOn("rule-1".into(), true));
    assert!(label(&app).is_some());
    app.drawing_set_update(DrawingSetMessage::RuleOn("rule-1".into(), false));
    assert_eq!(label(&app), None);
    // a rule of the set is turned off the same way
    let beam = Described { class: "IfcBeam".into(), name: "L1".into(), ..Described::default() };
    app.drawing_set_update(DrawingSetMessage::RuleOn("beams".into(), false));
    assert_eq!(app.library.drawing_set(&key).unwrap().annotate(&beam).label, None);
}
