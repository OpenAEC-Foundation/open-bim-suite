#![allow(dead_code)]
use suite_validator::panel::*;
use crate::app::{App};
use crate::model::Model;
use crate::selection::Pickable;
use std::sync::Arc;
use suite_validator::panel::packages::*;
use crate::app::ext::*;
use suite_validator::inform::{MATERIAL};
use crate::app::kinds::validator::work_packages::{Stage};
use crate::collab::rules::{Others};
use std::collections::HashSet;


use crate::app::project_file::{Opening, Project};

use crate::model::ElementKey;

use std::path::Path;

fn delivery(path: &Path, second_steel: bool) -> Arc<Model> {
    let mut model = super::panel::two_blocks();
    model.path = path.into();
    for (id, material) in [
        (1, "S355J2"),
        (2, if second_steel { "Staal" } else { "Beton" }),
    ] {
        // the second by a property of the file's own name
        let props = if id == 1 { serde_json::json!({"GlobalId":format!("guid-{id}"),"Material":material,"Name":format!("Part {id}")}) } else { serde_json::json!({"GlobalId":format!("guid-{id}"),"Pset_Pieters.Materiaal":material,"Name":format!("Part {id}")}) };
        model.props.insert(id, props.to_string());
    }
    Arc::new(model)
}

#[test]
fn a_group_of_all_the_steel_lies_over_the_view_goes_into_the_package_and_is_bought_by_type() {
    let mut app = App::default();
    app.set_model(delivery(&std::env::temp_dir().join("group-test").join("design.ifc"), false));
    let _ = app.collab_update(Event::Tab(Tab::Packages));
    let _ = app.package_action(Action::Name("Staalconstructie".into()));
    let _ = app.package_action(Action::Create);
    // all the steel: the part of S355, not the one of concrete
    let _ = app.package_action(Action::GroupSteel);
    let group = app.work_packages.packages[0].group.clone();
    assert_eq!(group.property, MATERIAL);
    assert_eq!(app.group_elements(&group), [1]);
    // over the view: the steel in amber, the rest see-through
    let _ = app.package_action(Action::GroupShow);
    let view = app.collab.views.view.clone().expect("the filter over the view");
    assert_eq!(view.others, Others::SeeThrough);
    assert_eq!(app.view_rules_taking(&view).keys().copied().collect::<Vec<_>>(), [1]);
    // a value typed narrows it, and the view follows
    let _ = app.package_action(Action::GroupValue("beton".into()));
    let view = app.collab.views.view.clone().unwrap();
    assert_eq!(app.view_rules_taking(&view).keys().copied().collect::<Vec<_>>(), [2]);
    // one that takes nothing shows nothing in amber
    let _ = app.package_action(Action::GroupValue("hout".into()));
    let view = app.collab.views.view.clone().unwrap();
    assert!(app.view_rules_taking(&view).is_empty());
    let _ = app.package_action(Action::GroupSteel);
    // into the package, once
    let _ = app.package_action(Action::GroupAdd);
    let _ = app.package_action(Action::GroupAdd);
    assert_eq!(app.work_packages.packages[0].members.len(), 1);
    // off again
    let _ = app.package_action(Action::GroupShow);
    assert!(app.collab.views.view.is_none());
    // kept as a view of the rule set, once by its name
    app.collab.rule_set = 0;
    let _ = app.package_action(Action::GroupKeep);
    let _ = app.package_action(Action::GroupKeep);
    let views = &app.collab.rules().unwrap().views;
    assert_eq!(views.iter().filter(|v| v.name == "Staalconstructie").count(), 1);
    // its quantities by type, to buy it by
    let _ = app.package_action(Action::Quantities);
    let table = app.schedules.iter().find(|s| s.name.starts_with("Staalconstructie")).expect("the quantities");
    assert_eq!(table.rows.last().map(|r| r.elements.clone()), Some(vec![1]));
}

#[test]
fn review_delivery_across_models_and_switch_only_the_linked_parts() {
    let folder = std::env::temp_dir().join("package-test");
    let a = folder.join("design.ifc");
    let b = folder.join("supplier.ifc");
    let mut app = App::default();
    app.set_model(delivery(&a, false));
    let _ = app.collab_update(Event::Tab(Tab::Packages));
    let _ = app.package_action(Action::Name("Staal".into()));
    let _ = app.package_action(Action::Create);
    let _ = app.package_action(Action::Steel(true));
    assert_eq!(app.collab.packages.candidates, [1]);
    assert!(app.work_packages.packages[0].members.is_empty());
    app.collab_select([1, 2]);
    let _ = app.package_action(Action::AddSelection);
    app.collab_select([1]);
    let _ = app.package_action(Action::Supersede);
    app.add_model(delivery(&b, false));
    let new = app
        .model
        .as_ref()
        .unwrap()
        .element_with_key(ElementKey {
            model: 1,
            source: 1,
        })
        .unwrap();
    assert_eq!(app.collab.packages.candidates, [new]);
    assert_eq!(app.work_packages.packages[0].members.len(), 2);
    let _ = app.package_action(Action::Preview(new));
    assert_eq!(app.sel.items(), &[Pickable::Element(new)]);
    let _ = app.package_action(Action::Confirm(new));
    let _ = app.package_action(Action::Confirm(new));
    let _ = app.package_action(Action::Replace);
    assert_eq!(app.collab.packages.hidden, HashSet::from([new]));
    let _ = app.package_action(Action::Status(Stage::Final));
    assert_eq!(app.collab.packages.hidden, HashSet::from([1]));
    assert_eq!(app.work_packages.packages[0].members.len(), 3);
    let units = app.explode_index.as_ref().unwrap();
    for (id, hidden) in [(1, true), (2, false), (new, false)] {
        assert_eq!(
            app.units[units.element_unit(id).unwrap()][3] as u8 & crate::units::UNIT_HIDDEN
                != 0,
            hidden
        );
    }
    let project = Project::read(&app.project_now(&folder).write()).unwrap();
    let mut again = App::default();
    again.set_model(delivery(&a, false));
    again.add_model(delivery(&b, true));
    again.project_opening = Some(Opening {
        project,
        folder,
        missing: vec![],
    });
    again.settle_project();
    assert_eq!(again.work_packages, app.work_packages);
    assert_eq!(again.collab.packages.hidden, HashSet::from([1]));
    let fresh = again
        .model
        .as_ref()
        .unwrap()
        .element_with_key(ElementKey {
            model: 1,
            source: 2,
        })
        .unwrap();
    assert_eq!(again.collab.packages.candidates, [fresh]);
    let _ = again.package_action(Action::Status(Stage::Review));
    assert_eq!(again.collab.packages.hidden, HashSet::from([new]));
}
