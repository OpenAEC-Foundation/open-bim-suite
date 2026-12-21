use super::modeller_lib::{click, modelling};
use crate::app::ext::*;
use crate::app::modeller::keys::ModelKey;
use suite_modeller::transform::TransformKind;
use crate::app::Message;
use bim_core::ElementId;
use openaec_ui::Language::English;
use suite_modeller::{GroupsExt, ModelTool};

/// Two walls of 4 m, 2 m apart, with no tool on.
fn two_walls() -> crate::app::App {
    let mut app = modelling();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    for y in [0.0, 2.0] {
        click(&mut app, 0.0, y);
        click(&mut app, 4.0, y);
        let _ = app.update(Message::Escape);
    }
    app.select_tool();
    assert_eq!(app.modeller.model.len(), 2);
    app
}

#[test]
fn the_selected_elements_become_one_group_in_one_step_and_come_apart_again() {
    let mut app = two_walls();
    let walls = [ElementId(1), ElementId(2)];
    // one element selected is no group to make
    app.select_modelled(walls[0]);
    let _ = app.update(Message::ModelKey(ModelKey::Group, English));
    assert!(app.modeller.model.groups().is_empty());
    // both: one group, picked whole
    app.select_modelled_group(&walls);
    let _ = app.update(Message::ModelKey(ModelKey::Group, English));
    let groups = app.modeller.model.groups().to_vec();
    assert_eq!((groups.len(), groups[0].name.as_str(), &groups[0].members[..]), (1, "Group 1", &walls[..]));
    assert_eq!(app.selected_group(), Some(groups[0].id));
    // one step back and it is no group; forward and it is again
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.groups().is_empty(), "grouping is one step");
    assert_eq!(app.modeller.model.len(), 2);
    let _ = app.update(Message::Redo);
    assert_eq!(app.modeller.model.groups().len(), 1);
    // taken apart, the walls stay
    app.select_modelled_group(&walls);
    let _ = app.update(Message::ModelKey(ModelKey::Ungroup, English));
    assert!(app.modeller.model.groups().is_empty());
    assert_eq!((app.modeller.model.len(), app.selected_modelled().len()), (2, 2));
}

#[test]
fn a_click_on_an_element_of_a_group_picks_the_group_and_a_second_click_that_element() {
    let mut app = two_walls();
    let walls = [ElementId(1), ElementId(2)];
    app.select_modelled_group(&walls);
    assert!(app.group_selected());
    // nothing picked, then one of them: the whole group
    app.sel.clear();
    app.selection_changed();
    app.select_modelled(walls[1]);
    assert!(app.pick_whole_group(&[]));
    assert_eq!(app.selected_modelled().len(), 2);
    // with the group picked already, the click stays on that one
    let was = app.selected_modelled();
    app.select_modelled(walls[1]);
    assert!(!app.pick_whole_group(&was));
    assert_eq!(app.selected_modelled(), [walls[1]]);
}

#[test]
fn a_group_copied_whole_is_a_group_of_its_copies_with_a_mark_of_its_own() {
    let mut app = two_walls();
    let walls = [ElementId(1), ElementId(2)];
    app.select_modelled_group(&walls);
    assert!(app.group_selected());
    let hull = app.modeller.model.groups()[0].id;
    app.set_group_assembly(hull, true);
    app.rename_group(hull, "Hull");
    assert_eq!(app.modeller.model.group(hull).unwrap().mark.as_deref(), Some("A1"));
    // CO: 6 m along y
    app.select_modelled_group(&walls);
    let _ = app.update(Message::Transform(TransformKind::Copy));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 6.0);
    let _ = app.update(Message::Escape);
    assert_eq!(app.modeller.model.len(), 4);
    let groups = app.modeller.model.groups();
    assert_eq!(groups.len(), 2, "{groups:?}");
    assert_eq!((groups[1].name.as_str(), groups[1].members.len(), groups[1].mark.as_deref()), ("Hull", 2, Some("A2")));
    assert!(groups[1].members.iter().all(|id| !walls.contains(id)));
    // a mark another assembly has is refused, and says so
    app.set_group_mark(groups[1].id, "A1");
    assert_eq!(app.modeller.refusal, Some(bim_core::Refusal::MarkTaken));
    assert_eq!(app.modeller.model.groups()[1].mark.as_deref(), Some("A2"));
}

#[test]
fn groups_are_kept_in_the_file_and_read_again() {
    let mut app = two_walls();
    let walls = [ElementId(1), ElementId(2)];
    app.select_modelled_group(&walls);
    assert!(app.group_selected());
    let id = app.modeller.model.groups()[0].id;
    app.set_group_assembly(id, true);
    // what is written holds the groups, and a model read from it has them
    let scene = app.model.clone().expect("the modelled project is shown");
    let written = crate::export::ifcx::write_value(&scene, &app.document, "hull.ifcx", false).to_string();
    assert!(written.contains("openaec::groups"), "the groups are in the file");
    let source = crate::loaders::Source::Bytes { name: "hull.ifcx".into(), data: std::sync::Arc::new(written.into_bytes()) };
    let read = crate::loaders::load_stack(&[source], &crate::loaders::Progress::default()).expect("the file opens");
    let mut again = modelling();
    let _ = again.update(Message::Loaded(Ok(std::sync::Arc::new(read))));
    let groups = again.modeller.model.groups();
    assert_eq!((groups.len(), groups[0].members.len(), groups[0].mark.as_deref()), (1, 2, Some("A1")));
}
