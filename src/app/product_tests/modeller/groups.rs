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
    app.modeller.in_modeller = true;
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
fn a_click_on_an_element_of_a_group_picks_the_group_and_tab_goes_into_it() {
    let mut app = two_walls();
    let walls = [ElementId(1), ElementId(2)];
    app.select_modelled_group(&walls);
    assert!(app.group_selected());
    // nothing picked, then one of them: the whole group
    app.sel.clear();
    app.selection_changed();
    app.select_modelled(walls[1]);
    assert!(app.pick_whole_group(&[], false));
    assert_eq!(app.selected_modelled().len(), 2);
    // again, with the group picked already: still the whole group
    let was = app.selected_modelled();
    app.select_modelled(walls[1]);
    assert!(app.pick_whole_group(&was, false));
    assert_eq!(app.selected_modelled().len(), 2);
    // Tab goes into it: nothing picked yet, and a click picks that element alone
    assert!(app.wants_tab());
    let _ = app.update(Message::EditProfile);
    assert!(app.open_group().is_some() && app.selected_modelled().is_empty());
    app.select_modelled(walls[1]);
    assert!(!app.pick_whole_group(&[], false));
    assert_eq!(app.selected_modelled(), [walls[1]]);
    // Tab on that element edits it, and the group stays open
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_some() || app.modeller.edit.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.is_none() && app.modeller.edit.is_none() && app.open_group().is_some());
    // Esc lets the element go, and once more leaves the group, picked whole
    while !app.selected_modelled().is_empty() && app.open_group().is_some() {
        let _ = app.update(Message::Escape);
    }
    let _ = app.update(Message::Escape);
    assert!(app.open_group().is_none());
    assert_eq!(app.selected_modelled().len(), 2);
}

#[test]
fn an_element_outside_the_open_group_closes_it_and_shift_takes_a_group_as_one() {
    let mut app = two_walls();
    let walls = [ElementId(1), ElementId(2)];
    let other = app.modeller.model.add(app.modeller.model.get(walls[0]).unwrap().clone()).unwrap();
    app.show_modelled();
    app.select_modelled_group(&walls);
    assert!(app.group_selected());
    assert!(app.wants_tab(), "{:?} of {:?}", app.selected_modelled(), app.modeller.model.groups());
    let _ = app.update(Message::EditProfile);
    assert!(app.open_group().is_some());
    app.select_modelled(other);
    app.pick_whole_group(&[], false);
    assert!(app.open_group().is_none());
    assert_eq!(app.selected_modelled(), [other]);
    // with Shift one of its elements brings the group along, and takes it away again
    let toggle = |app: &mut crate::app::App| {
        let was = app.selected_modelled();
        let shown = app.shown_modelled(walls[0]).unwrap();
        app.click(Some(crate::selection::Pickable::Element(shown)), true);
        app.pick_whole_group(&was, true);
    };
    toggle(&mut app);
    assert_eq!(app.selected_modelled().len(), 3);
    toggle(&mut app);
    assert_eq!(app.selected_modelled(), [other]);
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

#[test]
fn the_drawing_of_a_group_measures_through_the_faces_of_its_concrete() {
    // two walls of 4 m, 2 m apart, and one across between their faces, all with nets
    let mut app = two_walls();
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    click(&mut app, 2.0, 0.1);
    click(&mut app, 2.0, 1.9);
    let _ = app.update(Message::Escape);
    app.select_tool();
    let walls = [ElementId(1), ElementId(2), ElementId(3)];
    for id in walls {
        let mut e = app.modeller.model.get(id).unwrap().clone();
        e.nets = Some(bim_core::reinforcement::Nets { cover: None, bottom: bim_core::reinforcement::Net { diameter: 0.008, spacing: 0.15 }, top: None, cages: None });
        app.modeller.model.replace(e).unwrap();
    }
    app.show_modelled();
    app.select_modelled_group(&walls);
    assert!(app.group_selected());
    let id = app.modeller.model.groups()[0].id;
    let (plans, sections, sheets) = (app.document.plans().len(), app.document.sections().len(), app.document.sheets().len());
    app.assembly_drawing(id, English);
    // a formwork drawing (plan, isometric view, two sections) and a reinforcement drawing (plan,
    // bending schedule, two sections), each on a sheet with its four parts
    assert_eq!((app.document.plans().len(), app.document.sections().len(), app.document.sheets().len()), (plans + 3, sections + 5, sheets + 2));
    assert!(app.document.sheets()[sheets..].iter().all(|s| s.views.len() == 4));
    assert_eq!(app.document.sections()[sections..].iter().filter(|s| s.is_isometric()).count(), 1);
    // the bending schedule lists the bars of the three walls, with their weight under it
    let schedule = app.document.plans().last().unwrap().path.clone();
    let cells: Vec<String> = app.document.view_tags(&schedule).iter().map(|n| n.text.clone()).collect();
    assert!(["Wall 1", "Wall 2", "Wall 3"].iter().all(|w| cells.iter().any(|c| c == w)), "{cells:?}");
    // the chain up the side of the plan goes through the faces of the walls, not through the
    // ends of the bars in them: 0.2 wall, 1.6 clear, 0.2 wall (the walls stand on y 0 and y 2)
    let plan = app.document.plans()[plans].path.clone();
    let (dims, crop) = app.document.view_marks(&plan).unwrap();
    assert!(crop.is_some());
    let up: Vec<Vec<f64>> = dims.iter().filter(|d| (d.from[0] - d.to[0]).abs() < 1e-9).map(|d| d.references().map(|(q, _)| (q[1] * 1000.0).round() / 1000.0).collect()).collect();
    assert!(up.contains(&vec![-0.1, 0.1, 1.9, 2.1]), "{up:?}");
    // every wall with nets says so in the plan
    let bars = app.document.plans()[plans + 1].path.clone();
    let tags = app.document.view_tags(&bars).to_vec();
    assert_eq!(tags.iter().filter(|n| n.text.contains("#\u{d8}8-150")).count(), 3, "{:?}", tags.iter().map(|n| &n.text).collect::<Vec<_>>());
    // as labels that hold on to their walls
    assert_eq!(app.document.view_labels(&bars).iter().map(|l| l.element).collect::<std::collections::BTreeSet<_>>(), walls.iter().map(|w| w.0).collect());
    // the plan shows the marks of its own two sections
    let marks: Vec<String> = crate::drawing2d::plan_sections(&app.document, &plan).into_iter().map(|(mark, ..)| mark).collect();
    assert_eq!(marks, ["A", "B"]);
    // every end of a dimension holds on to a wall, in the plan and in the sections
    let views: Vec<String> = std::iter::once(plan.clone()).chain(app.document.sections()[sections..].iter().filter(|s| !s.is_isometric()).take(2).map(|s| s.path.clone())).collect();
    for view in &views {
        for d in app.document.view_marks(view).unwrap().0 {
            assert!(d.references().all(|(_, a)| a.is_some()), "{view}: {d:?}");
        }
    }
    // so a wall that gets thicker takes its faces along: 0.2 becomes 0.3
    let thick = |app: &crate::app::App, view: &str, end: usize| app.document.view_marks(view).unwrap().0.iter()
        .filter(|d| d.references().count() == 4 && d.axis()[usize::from(view == plan)].abs() > 0.5).map(|d| {
            let at: Vec<[f64; 2]> = d.measured_ends().to_vec().into_iter().chain(d.references().map(|(q, _)| q)).collect();
            let way = usize::from(view == plan);
            ((at[2 + end][way] - at[3 + end][way]).abs() * 1000.0).round()
        }).next();
    assert_eq!(thick(&app, &plan, 0), Some(200.0));
    let mut e = app.modeller.model.get(ElementId(1)).unwrap().clone();
    let bim_core::Shape::Planar(p) = &mut e.shape else { panic!("a wall") };
    p.thickness = p.total_thickness() + 0.1;
    p.build_up = None;
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    assert_eq!(thick(&app, &plan, 0), Some(300.0));
}
