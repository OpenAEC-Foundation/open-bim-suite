use super::panel::two_blocks;
use crate::app::App;
use openaec_ui::Language;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use suite_validator::panel::*;
use suite_validator::ShapeChecksExt;
use bim_validator_core::ValidationStatus;
use glam::Vec3;

fn project() -> App {
    let mut app = App::default();
    app.set_model(Arc::new(two_blocks()));
    app.collab.refresh();
    app
}

#[test]
fn a_late_clash_run_cannot_attach_to_a_replacement_model() {
    let mut app = project();
    let _ = app.collab_update(Event::Clash);
    let run = app.collab.run;
    assert!(app.collab.clashing);
    app.set_model(Arc::new(two_blocks()));
    assert_ne!(app.collab.run, run);
    assert!(app.collab.cancel.load(Ordering::Relaxed));
    assert!(!app.collab.running && !app.collab.clashing);
}

#[test]
fn checks_start_with_a_custom_rule_alone() {
    let mut app = project();
    assert_eq!(app.collab.tab, Tab::Checks);
    for event in [Event::ModelChecks(false), Event::AddInfoRule, Event::Check] {
        let _ = app.collab_update(event);
    }
    assert!(!app.collab.running && app.collab.notice.is_some());
    // the rule is finished in the pop-up of one's own checks; closed, that check is ticked
    let _ = app.collab_update(Event::ShowAdvanced(true));
    let _ = app.collab_update(Event::InfoRuleField(0, 3, "FireRating".into()));
    let _ = app.collab_update(Event::ShowAdvanced(false));
    let _ = app.collab_update(Event::Check);
    assert!(app.collab.checking && app.collab.notice.is_none());
    let run = app.collab.run;
    let _ = app.collab_update(Event::Check);
    assert_eq!(app.collab.run, run);
    let _ = app.collab_update(Event::Cancel);
    assert!(app.collab.cancel.load(Ordering::Relaxed));
    assert!(!app.collab.running && !app.collab.checking);
    let _ = app.collab_update(Event::Checked(run, vec![Checked {
        model: 0, name: "old.ifc".into(), report: Err("cancelled".into()),
    }]));
    assert!(app.collab.checked.is_empty());
}

#[test]
fn a_model_left_out_takes_its_results_along_and_brings_them_back() {
    let mut app = project();
    // alone it is always checked
    let _ = app.collab_update(Event::CheckModel(0, false));
    assert!(app.checks_model(0));
    let mut steel = two_blocks();
    steel.path = "steel.ifc".into();
    app.models.push(crate::app::ModelEntry::new(Arc::new(steel), 1));
    assert!(!app.checks_model(0) && app.checks_model(1));
    let _ = app.collab_update(Event::CheckModel(0, true));
    app.collab.checked = (0..2).map(|model| Checked { model, name: format!("{model}.ifc"), report: Err("x".into()) }).collect();
    let places = |app: &App| app.collab.checked.iter().map(|c| c.model).collect::<Vec<_>>();
    let _ = app.collab_update(Event::CheckModel(0, false));
    assert_eq!(places(&app), [1]);
    let _ = app.collab_update(Event::CheckModel(0, true));
    assert_eq!(places(&app), [0, 1]);
}

#[test]
fn own_checks_are_kept_or_dropped_and_every_tick_comes_off() {
    let mut app = project();
    // closed with the cross: nothing kept, nothing ticked
    for event in [Event::ShowAdvanced(true), Event::Rooms(true), Event::DropAdvanced] {
        let _ = app.collab_update(event);
    }
    assert!(!app.collab.show_advanced && !app.collab.custom_rules().unwrap().rooms.on);
    assert_eq!(app.collab.check_set_places(), [0]);
    // kept: ticked with the others, and it can be unticked, as can the last one
    for event in [Event::ShowAdvanced(true), Event::Rooms(true), Event::ShowAdvanced(false)] {
        let _ = app.collab_update(event);
    }
    let own = app.collab.custom_set.unwrap();
    assert_eq!(app.collab.check_set_places(), [0, own]);
    let _ = app.collab_update(Event::CheckSet(own, false));
    assert_eq!(app.collab.check_set_places(), [0]);
    let _ = app.collab_update(Event::CheckSet(0, false));
    assert!(app.collab.check_set_places().is_empty());
}

#[test]
fn issues_of_the_same_findings_are_made_once() {
    let mut app = project();
    let mut report = partial_report("no file", "IFC4", Language::English);
    report.specifications[0].status = ValidationStatus::Failed;
    app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
    let _ = app.collab_update(Event::IssuesFromChecks);
    assert_eq!((app.collab.issues.topics.len(), app.collab.tab), (1, Tab::Issues));
    // again: none made, and the checks stay in view
    app.collab.tab = Tab::Checks;
    let _ = app.collab_update(Event::IssuesFromChecks);
    assert_eq!((app.collab.issues.topics.len(), app.collab.tab), (1, Tab::Checks));
    // the first one closed while the rule still fails: a new one
    app.collab.issues.topics[0].status = "Closed".into();
    let _ = app.collab_update(Event::IssuesFromChecks);
    assert_eq!(app.collab.issues.topics.len(), 2);
}

#[test]
fn an_issue_of_a_check_is_the_same_issue_whatever_it_is_called_and_whoever_makes_it() {
    let checked = |app: &mut App| {
        let mut report = partial_report("no file", "IFC4", Language::English);
        report.specifications[0].status = ValidationStatus::Failed;
        app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
    };
    let mut app = project();
    checked(&mut app);
    let _ = app.collab_update(Event::IssuesFromChecks);
    let guid = app.collab.issues.topics[0].guid.clone();
    // given another title, then checked again: still the one issue
    app.collab.issues.topics[0].title = "Fire rating of the walls".into();
    checked(&mut app);
    let _ = app.collab_update(Event::IssuesFromChecks);
    assert_eq!(app.collab.issues.topics.len(), 1);
    // someone else makes it of the same check: it has the same identifier, so the two are
    // one issue where their issues come together
    let mut other = project();
    checked(&mut other);
    let _ = other.collab_update(Event::IssuesFromChecks);
    assert_eq!(other.collab.issues.topics[0].guid, guid);
    // closed while the rule still fails: the next one is an issue of its own
    app.collab.issues.topics[0].status = "Closed".into();
    let _ = app.collab_update(Event::IssuesFromChecks);
    assert_eq!(app.collab.issues.topics.len(), 2);
    assert_ne!(app.collab.issues.topics[1].guid, guid);
    // and that one too is made once
    app.collab.issues.topics[1].title = "Again".into();
    let _ = app.collab_update(Event::IssuesFromChecks);
    assert_eq!(app.collab.issues.topics.len(), 2);
}

#[test]
fn an_issue_holds_a_rule_one_element_or_a_rule_on_a_storey() {
    use crate::app::kinds::validator::state::IssuesPer;
    let finding = |id: u32, storey: Option<&str>| bim_validator_core::Finding {
        express_id: id,
        global_id: Some(format!("guid-{id}")),
        entity_type: "IfcWall".into(),
        facet: String::new(),
        status: ValidationStatus::Failed,
        reason: "no fire rating".into(),
        comparison: None,
        name: Some(format!("Wall {id}")),
        storey: storey.map(str::to_string),
    };
    let made = |per: IssuesPer| {
        let mut app = project();
        let mut report = partial_report("no file", "IFC4", Language::English);
        report.specifications[0].status = ValidationStatus::Failed;
        report.specifications[0].findings = vec![finding(1, Some("Ground")), finding(2, Some("Ground")), finding(3, Some("First")), finding(4, None)];
        report.specifications[0].failed_count = 4;
        app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
        let _ = app.collab_update(Event::IssuesPer(per));
        let _ = app.collab_update(Event::IssuesFromChecks);
        app.collab.issues.topics.iter().map(|t| (t.title.clone(), t.viewpoints[0].selection.len())).collect::<Vec<_>>()
    };
    // as it was: the rule, with all four
    let rule = made(IssuesPer::Rule);
    assert_eq!((rule.len(), rule[0].1), (1, 4), "{rule:?}");
    // one for each element, named after it
    let each = made(IssuesPer::Finding);
    assert_eq!(each.len(), 4, "{each:?}");
    assert!(each.iter().all(|(_, picked)| *picked == 1) && each[0].0.ends_with("· Wall 1 (IfcWall)"), "{each:?}");
    // one for each storey, and one for what is on none
    let storeys = made(IssuesPer::RuleStorey);
    assert_eq!(storeys.iter().map(|(title, picked)| (title.rsplit("· ").next().unwrap(), *picked)).collect::<Vec<_>>(), [("Ground", 2), ("First", 1), ("no storey", 1)], "{storeys:?}");
}

#[test]
fn a_finding_gets_a_box_with_room_around_it_and_the_camera_on_that_box() {
    let mut app = project();
    let full = app.fitted(app.camera).distance;
    let _ = app.collab_update(Event::Finding(0, 2));
    let cut = app.collab.clash_cut.expect("the finding's own box");
    assert!(app.section_on && app.section == Some(cut));
    let element = app.selection_bounds().unwrap();
    // room around the element on every side, not just the element
    assert!(cut.contains(Vec3::from_array(element.min) - Vec3::splat(0.4)));
    assert!(cut.contains(Vec3::from_array(element.max) + Vec3::splat(0.4)));
    let close = app.anim.unwrap().1.distance;
    assert!(close < full);
    // isolated or not, the box stays in frame
    let _ = app.collab_update(Event::Isolate(true));
    assert_eq!(app.anim.unwrap().1.distance, close);
    let _ = app.collab_update(Event::Isolate(false));
    assert_eq!(app.anim.unwrap().1.distance, close);
    // only zooming in: the box gone, and the next finding closes on it without one
    let _ = app.collab_update(Event::OnClick(OnClick::Zoom));
    assert!(!app.section_on && app.collab.clash_cut.is_none());
    let _ = app.collab_update(Event::Finding(0, 2));
    assert!(!app.section_on);
    assert_eq!(app.anim.unwrap().1.distance, close);
}

#[test]
fn file_errors_keep_geometry_checks_but_never_give_a_quality_score() {
    let mut app = project();
    let _ = app.collab_update(Event::Check);
    let run = app.collab.run;
    let _ = app.collab_update(Event::Checked(run, vec![Checked {
        model: 0, name: "house.ifc".into(), report: Err("Invalid entity #22".into()),
    }]));
    let report = app.collab.checked[0].report.as_ref().unwrap();
    assert_eq!(report.status, ValidationStatus::NotCheckable);
    assert_eq!(report.specifications[0].reasons, ["Invalid entity #22"]);
    assert!(report.specifications.iter().any(|s| s.identifier.as_deref() == Some("GEO-LOOSE")));
    assert!(quality_score(report.specifications.iter()).is_none());
}

#[test]
fn cancelling_a_pdf_drops_the_job_and_restores_the_view() {
    let mut app = project();
    let original = app.camera;
    let _ = app.collab_update(Event::ExportTo(Report::Pdf, Some("cancelled.pdf".into())));
    assert!(app.collab.report_job.is_some());
    app.camera.distance *= 2.0;
    let _ = app.collab_update(Event::Cancel);
    assert!(app.collab.report_job.is_none() && !app.collab.running);
    assert_eq!(app.camera.distance, original.distance);
}

#[test]
fn failed_files_are_reported_instead_of_skipped() {
    let mut app = project();
    let _ = app.collab_update(Event::ModelChecks(false));
    let rules = app.collab.rules().unwrap().clone();
    let mut files = vec![Checked { model: 0, name: "broken.ifc".into(), report: Err("unexpected record".into()) }];
    app.prepare_check_results(&mut files, &rules);
    app.collab.checked = files;
    for kind in [Report::Csv, Report::Json, Report::Html] {
        let text = app.collab_text_report(kind, Language::Dutch);
        assert!(text.contains("broken.ifc") && text.contains("unexpected record"));
    }
}

#[test]
fn results_belong_to_the_checked_models_and_rules() {
    let mut app = project();
    let _ = app.collab_update(Event::Check);
    let run = app.collab.run;
    let _ = app.collab_update(Event::Checked(run, vec![]));
    assert!(!app.collab.checked.is_empty());
    assert!(!app.collab.show_check_settings && !app.collab.checking);
    let _ = app.collab_update(Event::ShowCheckSettings(true));
    assert!(!app.collab.checked.is_empty());
    let _ = app.collab_update(Event::Ils(true));
    assert!(app.collab.checked.is_empty());
    let _ = app.collab_update(Event::Check);
    let run = app.collab.run;
    app.set_model(Arc::new(two_blocks()));
    let _ = app.collab_update(Event::Checked(run, vec![]));
    assert!(!app.collab.running && app.collab.checked.is_empty());
}

#[test]
fn an_own_rules_class_and_property_are_picked_from_lists() {
    use crate::collab::bsdd::{Class, Property};
    let mut app = project();
    for event in [Event::ShowAdvanced(true), Event::AddInfoRule, Event::InfoPick(Some((0, 1)))] {
        let _ = app.collab_update(event);
    }
    // the model's classes counted; bSDD only when asked for, then once
    assert_eq!(app.collab.info_pick, Some((0, 1)));
    assert_eq!(app.collab.info_classes, [("IfcPipeSegment".to_string(), 1), ("IfcWall".to_string(), 1)]);
    assert!(app.collab.bsdd_asking.is_empty());
    let _ = app.collab_update(Event::InfoBsdd);
    assert!(app.collab.info_bsdd && app.collab.bsdd_asking.contains(""));
    let _ = app.collab_update(Event::BsddClasses(Ok(vec![Class { code: "IfcWall".into(), name: "Wall".into() }])));
    assert!(app.collab.bsdd_asking.is_empty() && matches!(app.collab.bsdd_classes, Some(Ok(_))));
    let _ = app.collab_update(Event::InfoSearch("pipe".into()));
    let _ = app.collab_update(Event::InfoClass(0, " IfcPipeSegment ".into()));
    assert_eq!(app.collab.info_pick, None);
    // a class picked asks nothing: its set and property pickers ask when they open
    assert!(app.collab.info_search.is_empty() && app.collab.bsdd_asking.is_empty());
    let rule = || app.collab.custom_rules().unwrap().info_rules[0].clone();
    assert_eq!(rule().class, "IfcPipeSegment");
    let p = Property { set: "Pset_PipeSegmentTypeCommon".into(), code: "NominalDiameter".into(), name: "Nominal Diameter".into() };
    let _ = app.collab_update(Event::BsddProperties("ifcpipesegment".into(), Ok(vec![p.clone()])));
    let _ = app.collab_update(Event::InfoPick(Some((0, 3))));
    // known already: not asked again
    assert!(app.collab.bsdd_asking.is_empty());
    let _ = app.collab_update(Event::InfoProperty(0, p));
    let rule = app.collab.custom_rules().unwrap().info_rules[0].clone();
    assert_eq!((rule.set.as_str(), rule.property.as_str(), rule.name.as_str()), ("Pset_PipeSegmentTypeCommon", "NominalDiameter", "IfcPipeSegment · Nominal Diameter"));
    // a property typed keeps the rule's set
    let _ = app.collab_update(Event::InfoProperty(0, Property { set: String::new(), code: "Diameter".into(), name: String::new() }));
    let rule = app.collab.custom_rules().unwrap().info_rules[0].clone();
    assert_eq!((rule.set.as_str(), rule.property.as_str()), ("Pset_PipeSegmentTypeCommon", "Diameter"));
    let _ = app.collab_update(Event::InfoPick(Some((0, 1))));
    let _ = app.collab_update(Event::RemoveInfoRule(0));
    assert_eq!(app.collab.info_pick, None);
}
