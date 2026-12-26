#![allow(dead_code)]
use suite_validator::classify::*;
use crate::app::ext::*;
use crate::app::{App};
use crate::collab::rules::{ClassDef, ClassPair, ClassRule, Classification, Condition, RuleSet, Selector, Severity};
use crate::selection::Pickable;
use std::sync::Arc;



fn app() -> App {
    let mut app = App::default();
    app.set_model(Arc::new(super::panel::two_blocks()));
    app.collab.rule_sets.push(RuleSet::default());
    app
}

/// Two classes: walls by class, the rest by the name the elements have.
fn ours() -> Classification {
    Classification {
        name: "Ours".into(),
        all: false,
        classes: vec![
            ClassDef { code: "21".into(), name: "Walls".into(), colour: Some([200, 80, 60]), rules: vec![ClassRule { take: Selector::classes(&["IfcWall*"]), ..ClassRule::default() }] },
            ClassDef { code: "5-".into(), name: "Services".into(), colour: None, rules: vec![ClassRule { conditions: vec![Condition { property: "Name".into(), value: "x|e2".into() }], ..ClassRule::default() }] },
            ClassDef { code: "99".into(), name: "Never".into(), colour: None, rules: vec![ClassRule { conditions: vec![Condition { property: "Name".into(), value: "nothing".into() }], ..ClassRule::default() }] },
        ],
    }
}

#[test]
fn every_element_goes_in_the_first_class_that_takes_it_and_reads_as_a_property() {
    let mut app = app();
    app.collab.rules_mut().unwrap().classifications.push(ours());
    let key = key_of("Ours");
    assert_eq!(app.class_value(1, &key).as_deref(), Some("21 Walls"));
    assert_eq!(app.class_value(2, &key).as_deref(), Some("5- Services"));
    let model = app.model.clone().unwrap();
    assert_eq!(app.inform_value(&model, 2, 0, &key).as_deref(), Some("5- Services"), "a property like any other");
    // the classes moved: the services' rule now comes first for the pipe only, the wall stays
    app.collab.rules_mut().unwrap().classifications[0].classes[1].rules[0].conditions[0].value = "nothing".into();
    app.classes_changed();
    assert_eq!(app.class_value(2, &key), None, "sorted again after a change");
    // it shows among the properties to colour and count by
    app.inform_refresh();
    assert!(app.collab.inform.keys.iter().any(|k| k.key == key));
}

#[test]
fn the_classifications_of_a_project_are_kept_in_its_file_and_apply_when_it_opens() {
    use crate::app::project_file::{Opening, Project};
    let folder = std::env::temp_dir().join("o3v-classes");
    let mut app = app();
    {
        let rules = app.collab.rules_mut().unwrap();
        rules.classifications.push(ours());
        rules.class_matrix.push(ClassPair { classification: "Ours".into(), a: "5*".into(), b: "2*".into(), severity: Severity::Critical, accept: true, ..ClassPair::default() });
    }
    let text = app.project_now(&folder).write();
    assert!(text.contains("\"Services\""), "the classes are in the project file itself");
    let project = Project::read(&text).expect("a project");
    assert_eq!((project.classes.classifications.len(), project.classes.matrix.len()), (1, 1));
    // opened where the rule set in use has none: they are there, and the elements are sorted by them
    let mut again = self::app();
    let key = key_of("Ours");
    assert_eq!(again.class_value(1, &key), None);
    again.project_opening = Some(Opening { project: project.clone(), folder: folder.clone(), missing: Vec::new() });
    again.settle_project();
    let rules = again.collab.rules().unwrap();
    assert_eq!(rules.classifications, vec![ours()]);
    assert_eq!((rules.class_matrix[0].a.as_str(), rules.class_matrix[0].severity, rules.class_matrix[0].accept), ("5*", Severity::Critical, true));
    assert_eq!(again.class_value(1, &key).as_deref(), Some("21 Walls"));
    assert_eq!(again.class_value(2, &key).as_deref(), Some("5- Services"));
    // opened again over what is there: replaced by name, nothing doubled; a rule changed in the project wins
    let mut changed = project.clone();
    changed.classes.classifications[0]["classes"][1]["code"] = "5x".into();
    again.project_opening = Some(Opening { project: changed, folder: folder.clone(), missing: Vec::new() });
    again.settle_project();
    let rules = again.collab.rules().unwrap();
    assert_eq!((rules.classifications.len(), rules.class_matrix.len(), rules.classifications[0].classes[1].code.as_str()), (1, 1, "5x"));
    assert_eq!(again.class_value(2, &key).as_deref(), Some("5x Services"), "sorted again");
    let listed = again.classify_command(&serde_json::json!({ "action": "list" })).unwrap();
    assert_eq!(listed["kept_in_project"], serde_json::json!({ "classifications": 1, "pairs": 1 }));
    // An embedded rule set is available on opening, alongside the built-in ones.
    let mut late = App::default();
    late.set_model(Arc::new(super::panel::two_blocks()));
    late.project_opening = Some(Opening { project, folder, missing: Vec::new() });
    late.settle_project();
    assert!(late.collab.classify.pending.is_none());
    assert_eq!(late.collab.rules().unwrap().classifications, vec![ours()]);
    assert_eq!(late.class_value(1, &key).as_deref(), Some("21 Walls"));
    let count = late.collab.rule_sets.len();
    late.collab.refresh();
    assert_eq!(late.collab.rule_sets.len(), count);
    assert!(late.collab.rule_sets.len() > 1, "the rule sets the app comes with");
    assert_eq!(late.collab.rules().unwrap().classifications, vec![ours()]);
    assert!(late.collab.classify.pending.is_none());
    assert_eq!(late.class_value(1, &key).as_deref(), Some("21 Walls"));
}

#[test]
fn the_selection_sets_takeoffs_and_rule_views_of_a_project_are_kept_in_its_file_and_apply_when_it_opens() {
    use crate::app::kinds::validator::rules::{RuleView, SelectionSet, Takeoff};
    use crate::app::project_file::{Opening, Project};
    let folder = std::env::temp_dir().join("o3v-project-sets");
    let mut app = app();
    let set = |name: &str, value: &str| SelectionSet { name: name.into(), property: "Name".into(), value: value.into(), keys: Vec::new() };
    {
        let rules = app.collab.rules_mut().unwrap();
        rules.selection_sets.push(set("Fire walls", "fire*"));
        rules.takeoffs.push(Takeoff { name: "Walls by level".into(), group_by: vec!["level".into()], ..Takeoff::default() });
        rules.views.push(RuleView { name: "Structure only".into(), ..RuleView::default() });
    }
    let text = app.project_now(&folder).write();
    let project = Project::read(&text).expect("a project");
    assert_eq!((project.classes.selection_sets.len(), project.classes.takeoffs.len(), project.classes.views.len()), (1, 1, 1));
    // opened where the rule set has none of them: they are there
    let mut again = self::app();
    again.project_opening = Some(Opening { project: project.clone(), folder: folder.clone(), missing: Vec::new() });
    again.settle_project();
    let rules = again.collab.rules().unwrap();
    assert_eq!((rules.selection_sets.clone(), rules.takeoffs[0].name.as_str(), rules.views[0].name.as_str()), (vec![set("Fire walls", "fire*")], "Walls by level", "Structure only"));
    // opened again over what is there: one of the same name is replaced, none is doubled
    let mut changed = project;
    changed.classes.selection_sets[0]["value"] = "fire-rated*".into();
    again.project_opening = Some(Opening { project: changed, folder, missing: Vec::new() });
    again.settle_project();
    let rules = again.collab.rules().unwrap();
    assert_eq!((rules.selection_sets.len(), rules.selection_sets[0].value.as_str(), rules.takeoffs.len(), rules.views.len()), (1, "fire-rated*", 1, 1));
}

#[test]
fn colouring_by_a_classification_takes_its_class_colours_and_keeps_the_unclassified_apart() {
    let mut app = app();
    let mut c = ours();
    c.classes[1].rules[0].conditions[0].value = "nothing".into();
    app.collab.rules_mut().unwrap().classifications.push(c);
    let _ = app.classify_handle(Event::ColourBy);
    let legend = &app.collab.inform.legend;
    assert_eq!(legend[0].value, "21 Walls");
    assert_eq!(legend[0].color, [200, 80, 60]);
    assert_eq!(legend.last().unwrap().ids, vec![2], "the pipe, in no class");
}

#[test]
fn a_pair_of_classes_is_a_clash_test_with_its_weight_and_agreement_and_its_issue_carries_the_classes() {
    let mut app = app();
    {
        let rules = app.collab.rules_mut().unwrap();
        rules.classifications.push(ours());
        rules.class_matrix.push(ClassPair { classification: "Ours".into(), a: "5*".into(), b: "2*".into(), severity: Severity::Critical, ..ClassPair::default() });
        // a pair one of whose sides takes nothing makes no test
        rules.class_matrix.push(ClassPair { classification: "Ours".into(), a: "99".into(), b: "2*".into(), ..ClassPair::default() });
    }
    let tests = app.class_clash_tests(&app.collab.rules().unwrap().clone());
    assert_eq!(tests.len(), 1);
    assert_eq!((tests[0].a.only.as_slice(), tests[0].b.only.as_slice()), (&[2u64][..], &[1u64][..]));
    // run with the rule set: the pipe sunk into the wall is a critical clash of the pair
    app.collab_now(None, None, Some("clash")).unwrap();
    let row = app.collab.clashes.iter().find(|c| c.rule == "Ours: 5* × 2*").expect("the pair's clash").clone();
    assert_eq!((row.severity, row.decision), (Severity::Critical, suite_validator::panel::Decision::Open));
    // its issue: critical, with the classes of both as labels
    let k = app.collab.clashes.iter().position(|c| c.rule == row.rule).unwrap();
    let _ = app.collab_update(suite_validator::panel::Event::IssueFromClash(k));
    let topic = app.collab.issues.topics.last().unwrap();
    assert_eq!(topic.priority, "Critical");
    assert!(topic.labels.contains(&"5- Services".to_string()) && topic.labels.contains(&"21 Walls".to_string()), "{:?}", topic.labels);
    // agreed at once: the next run finds it agreed to
    app.collab.rules_mut().unwrap().class_matrix[0].accept = true;
    app.collab.rules_mut().unwrap().clash_memory.clear();
    app.collab.clashes.clear();
    app.collab_now(None, None, Some("clash")).unwrap();
    let row = app.collab.clashes.iter().find(|c| c.rule == "Ours: 5* × 2*").unwrap();
    assert_eq!(row.decision, suite_validator::panel::Decision::Accepted);
}

#[test]
fn an_element_may_be_in_every_class_that_takes_it() {
    let mut app = app();
    app.collab.rules_mut().unwrap().classifications.push(ours());
    // the last class takes everything
    app.collab.rules_mut().unwrap().classifications[0].classes[2].rules[0].conditions[0].value = "/./".into();
    app.classes_changed();
    let key = key_of("Ours");
    assert_eq!(app.class_value(1, &key).as_deref(), Some("21 Walls"), "the first wins");
    let _ = app.classify_handle(Event::All(true));
    assert_eq!(app.class_value(1, &key).as_deref(), Some("21 Walls; 99 Never"));
    // either class takes it: selected, counted, and as a property of a set
    let _ = app.classify_handle(Event::Select(Some(2)));
    assert_eq!(app.sel.len(), 2);
    let set = crate::collab::rules::SelectionSet { property: key, value: "99*".into(), ..Default::default() };
    assert_eq!(app.set_elements(&set).len(), 2);
    let report = app.classify_command(&serde_json::json!({ "action": "report", "index": 0 })).unwrap();
    assert_eq!((report["classes"][0]["elements"].as_u64(), report["classes"][2]["elements"].as_u64(), report["unclassified"].as_u64()), (Some(1), Some(2), Some(0)), "{report}");
    assert_eq!(app.class_labels(&[1, 2]), ["21 Walls", "99 Never", "5- Services"]);
}

#[test]
fn a_class_the_ifc_file_gives_is_a_property_rules_can_ask() {
    use suite_validator::inform::IN_FILE;
    let step = "ISO-10303-21;\nDATA;\n#1=IFCWALL('0123456789012345678901',$,'Wall',$,$,$,$,$);\n#2=IFCCLASSIFICATION('BSI','1',$,'NL-SfB',$,$,$);\n#3=IFCCLASSIFICATIONREFERENCE($,'22.11','Inner wall',#2,$,$);\n#4=IFCRELASSOCIATESCLASSIFICATION('0123456789012345678902',$,$,$,(#1),#3);\nENDSEC;\nEND-ISO-10303-21;\n";
    let mut model = super::panel::two_blocks();
    model.project.facts = Some(Arc::new(crate::loaders::ifc_facts::IfcFacts::read(step.as_bytes(), 1.0)));
    let mut app = App::default();
    app.set_model(Arc::new(model));
    let model = app.model.clone().unwrap();
    assert_eq!(app.inform_value(&model, 1, 0, IN_FILE).as_deref(), Some("22.11 Inner wall"));
    assert_eq!(app.inform_value(&model, 2, 0, IN_FILE), None, "the file says nothing of it");
    app.inform_refresh();
    assert!(app.collab.inform.keys.iter().any(|k| k.key == IN_FILE));
}

#[test]
fn one_tree_holds_the_elements_of_every_open_model() {
    use crate::app::Message;
    use openaec_ui::Language;
    use suite_app::app::common::element_tree::{TreeBy, TreeMessage};
    let step = "ISO-10303-21;\nDATA;\n#1=IFCWALL('0123456789012345678901',$,'Wall',$,$,$,$,$);\n#3=IFCBUILDINGSTOREY('0123456789012345678902',$,'Ground',$,$,$,$,$,$,0.);\n#5=IFCSYSTEM('0123456789012345678904',$,'Supply',$,$);\n#6=IFCRELCONTAINEDINSPATIALSTRUCTURE('0123456789012345678905',$,$,$,(#1),#3);\n#8=IFCRELASSIGNSTOGROUP('0123456789012345678907',$,$,$,(#1),$,#5);\nENDSEC;\nEND-ISO-10303-21;\n";
    let mut model = super::panel::two_blocks();
    model.project.facts = Some(Arc::new(crate::loaders::ifc_facts::IfcFacts::read(step.as_bytes(), 1.0)));
    model.path = "first.ifc".into();
    let mut app = App::default();
    app.set_model(Arc::new(model));
    let mut other = super::panel::two_blocks();
    other.path = "second.ifc".into();
    app.add_model(Arc::new(other));
    let names = |app: &App| app.element_tree().iter().map(|b| (b.name.clone(), b.count())).collect::<Vec<_>>();
    let by = |app: &mut App, by| drop(app.update(Message::ElementTree(TreeMessage::By(by))));
    by(&mut app, TreeBy::Model);
    assert_eq!(names(&app), [("first.ifc".to_string(), 2), ("second.ifc".to_string(), 2)]);
    // the wall of the first by its storey and its system, what has none last
    by(&mut app, TreeBy::Level);
    assert_eq!(names(&app), [("Ground".to_string(), 1), (String::new(), 3)]);
    by(&mut app, TreeBy::Group);
    assert_eq!(names(&app), [("Supply".to_string(), 1), (String::new(), 3)]);
    // a branch is selected with a click, in both models at once
    let _ = app.update(Message::ElementTree(TreeMessage::Select(1, None)));
    assert_eq!(app.sel.items().len(), 3);
    let id = app.element_tree()[0].under[0].1[0].id;
    let _ = app.update(Message::ElementTree(TreeMessage::Element(id)));
    assert_eq!(app.sel.items(), [Pickable::Element(id)]);
    // and found by typing
    let _ = app.update(Message::ElementTree(TreeMessage::Find("supply".into())));
    assert_eq!(names(&app), [("Supply".to_string(), 1)]);
    app.explorer_tab = crate::app::ExplorerTab::Elements;
    let mut pane = crate::app::test_ui_of(iced::Size::new(300.0, 600.0), app.elements_body(app.theme.palette(), Language::English));
    assert!(pane.find("Supply").is_ok());
    // by the numbers of elements in their files, all of them selected with Enter
    let number = app.model.as_ref().unwrap().element_key(id).source;
    let _ = app.update(Message::ElementTree(TreeMessage::Find(format!("{number}, 999999"))));
    let _ = app.update(Message::ElementTree(TreeMessage::SelectFound));
    let scene = app.model.clone().unwrap();
    assert!(!app.sel.is_empty() && app.sel.contains(Pickable::Element(id)));
    assert!(app.sel.items().iter().all(|p| matches!(p, Pickable::Element(e) if scene.element_key(*e).source == number)));
    let _ = app.update(Message::ElementTree(TreeMessage::Find("nothing like it".into())));
    assert!(app.element_tree().is_empty());
}

#[test]
fn a_zone_or_system_of_the_ifc_file_is_a_property_to_colour_and_select_by() {
    use suite_validator::inform::GROUPS;
    // the wall in a system itself and in a zone by the space that holds it
    let step = "ISO-10303-21;\nDATA;\n#1=IFCWALL('0123456789012345678901',$,'Wall',$,$,$,$,$);\n#3=IFCSPACE('0123456789012345678902',$,'0.01',$,$,$,$,'Hall',$,$,$);\n#4=IFCZONE('0123456789012345678903',$,'Zone A',$,$,$);\n#5=IFCSYSTEM('0123456789012345678904',$,'Supply',$,$);\n#6=IFCRELCONTAINEDINSPATIALSTRUCTURE('0123456789012345678905',$,$,$,(#1),#3);\n#7=IFCRELASSIGNSTOGROUP('0123456789012345678906',$,$,$,(#3),$,#4);\n#8=IFCRELASSIGNSTOGROUP('0123456789012345678907',$,$,$,(#1),$,#5);\nENDSEC;\nEND-ISO-10303-21;\n";
    let mut model = super::panel::two_blocks();
    model.project.facts = Some(Arc::new(crate::loaders::ifc_facts::IfcFacts::read(step.as_bytes(), 1.0)));
    let mut app = App::default();
    app.set_model(Arc::new(model));
    let model = app.model.clone().unwrap();
    assert_eq!(app.inform_value(&model, 1, 0, GROUPS).as_deref(), Some("Supply; Zone A"));
    assert_eq!(app.inform_value(&model, 2, 0, GROUPS), None);
    app.inform_refresh();
    assert!(app.collab.inform.keys.iter().any(|k| k.key == GROUPS));
    for value in ["Zone A", "sup*"] {
        let set = crate::collab::rules::SelectionSet { property: GROUPS.into(), value: value.into(), ..Default::default() };
        assert_eq!(app.set_elements(&set), [1], "{value}");
    }
}

#[test]
fn the_clashes_are_held_to_a_class() {
    let mut app = app();
    app.collab.rules_mut().unwrap().classifications.push(ours());
    app.collab.rules_mut().unwrap().clashes = vec![crate::collab::rules::ClashRule::default()];
    let _ = app.collab_command("collab_clashes", &serde_json::json!({ "action": "run" })).unwrap();
    let list = |app: &mut App, class: &str| app.collab_command("collab_clashes", &serde_json::json!({ "action": "list", "class": class })).unwrap()["total"].as_u64().unwrap();
    let all = list(&mut app, "");
    assert!(all > 0);
    assert_eq!(list(&mut app, "21"), all, "the wall is in each");
    assert_eq!(list(&mut app, "services"), all, "by its name");
    assert_eq!(list(&mut app, "99"), 0);
    // the class changed: the filter follows
    app.collab.rules_mut().unwrap().classifications[0].classes[0].code = "99".into();
    app.classes_changed();
    assert_eq!(list(&mut app, "99"), all);
    let _ = app.classify_handle(Event::Filter("9*".into()));
    assert_eq!(app.class_filter().map(|ids| ids.len()), Some(1));
}

#[test]
fn classes_are_edited_selected_and_a_report_counts_them_per_model() {
    let mut app = app();
    let _ = app.classify_handle(Event::Example);
    assert_eq!(app.collab.rules().unwrap().classifications[0].name, "NL-SfB");
    let report = app.classify_command(&serde_json::json!({ "action": "report", "index": 0 })).unwrap();
    let walls = report["classes"].as_array().unwrap().iter().find(|c| c["code"] == "22").unwrap().clone();
    assert_eq!(walls["elements"], 1, "{report}");
    assert_eq!(report["unclassified"], 0, "the pipe is a service: {report}");
    // a second NL-SfB gets a name of its own
    let _ = app.classify_handle(Event::Example);
    assert_eq!(app.collab.rules().unwrap().classifications[1].name, "NL-SfB 2");
    // the elements of a class selected
    let _ = app.classify_handle(Event::Pick(0));
    let c = app.collab.rules().unwrap().classifications[0].classes.iter().position(|c| c.code == "22").unwrap();
    let _ = app.classify_handle(Event::Select(Some(c)));
    assert_eq!(app.sel.items(), [Pickable::Element(1)]);
    // a class moved up and down, and removed
    let _ = app.classify_handle(Event::MoveClass(c, -1));
    assert_eq!(app.collab.rules().unwrap().classifications[0].classes[c - 1].code, "22");
    let _ = app.classify_handle(Event::RemoveClass(c - 1));
    assert!(app.collab.rules().unwrap().classifications[0].classes.iter().all(|k| k.code != "22"));
    assert_eq!(app.class_value(1, &key_of("NL-SfB")), None, "the wall in no class now");
}
