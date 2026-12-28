//! Labels on a floor plan: an object of its own that reads its element and follows it.
use suite_modeller::*;
use suite_modeller::transform::Map;
use crate::app::{App, Message};
use crate::document::{LabelField, LabelType};
use bim_core::ElementId;
use glam::DVec3;
use std::sync::Arc;

fn said(app: &App, plan: &str) -> Vec<(String, [f64; 2])> {
    app.document.view_tags(plan).iter().map(|n| (n.text.clone(), n.at)).collect()
}

fn wall_name(app: &App, id: u64) -> String {
    app.modeller.model.get(ElementId(id)).unwrap().name.clone()
}

fn height_type() -> LabelType {
    LabelType { name: "Height".into(), fields: vec![LabelField::Name, LabelField::Height], separator: " h=".into(), prefix: "[".into(), suffix: " m]".into(), size: 0.0025, text_type: None, face: Default::default(), frame: bim_library::annotate::Frame::Rectangle, leader: true, place: bim_library::annotate::Place::Above }
}

#[test]
fn a_label_says_what_its_element_says_and_follows_it() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    app.document.set_label_type(height_type());
    assert!(app.label_element(&plan, ElementId(2), "Height"));
    let name = wall_name(&app, 2);
    let before = said(&app, &plan);
    let [(text, at)] = before.as_slice() else { panic!("{before:?}") };
    assert_eq!(text, &format!("[{name} h=3.00 m]"));
    // the wall's middle is (3, 3): the text stands above it, and the frame and the leader are drawn
    assert!((at[0] - 3.0).abs() < 1e-9 && at[1] > 3.0, "{at:?}");
    assert_eq!(app.document.plan(&plan).unwrap().symbols.len(), 5);
    // the wall moved a metre north: the label went with it
    app.select_modelled(ElementId(2));
    app.transform_elements(&[ElementId(2)], &Map::Shift(DVec3::new(0.0, 1.0, 0.0)), false);
    let after = said(&app, &plan);
    assert!((after[0].1[1] - at[1] - 1.0).abs() < 1e-9 && (after[0].1[0] - at[0]).abs() < 1e-9, "{after:?}");
    // the wall made higher: the text says so
    app.type_element_field(crate::app::kinds::modeller::element_props::ElementField::Height, "3.4".into());
    assert_eq!(said(&app, &plan)[0].0, format!("[{name} h=3.40 m]"));
}

#[test]
fn a_door_is_labelled_in_its_swing_and_a_label_has_the_letters_of_a_text_type() {
    use crate::app::drawings::label_types::{LabelTypeChange as C, LabelTypeText};
    use bim_library::annotate::Place;
    let (mut app, plan) = super::dim_refs::dimensioned();
    let door = |rotation: f64| bim_core::Shape::Point(bim_core::PointDef { at: DVec3::new(2.0, 0.0, 0.0), rotation, size: DVec3::new(0.93, 0.04, 2.315), opening: Some(bim_core::OpeningKind::Door), mirrored: false, role: Default::default() });
    let id = app.add_element("Door", None, door(0.0)).unwrap();
    app.document.set_label_type(LabelType { place: Place::Centre, leader: false, frame: bim_library::annotate::Frame::None, ..height_type() });
    assert!(app.label_element(&plan, id, "Height"));
    let middle = said(&app, &plan)[0].1;
    // on the side its leaf opens to, half its width from the wall
    let edit = |app: &mut App, change: C| drop(app.update(Message::EditLabelType("Height".into(), change)));
    edit(&mut app, C::Place(Place::Swing));
    let swung = said(&app, &plan)[0].1;
    assert!((swung[0] - middle[0]).abs() < 1e-9 && (0.38..0.47).contains(&(swung[1] - middle[1])), "{middle:?} {swung:?}");
    // turned round it opens to the other side, and the label goes along
    let mut e = app.modeller.model.get(id).unwrap().clone();
    e = e.reshaped(&app.modeller.model.grid, door(std::f64::consts::PI));
    app.modeller.model.replace(e).unwrap();
    app.tag_plans();
    assert!((said(&app, &plan)[0].1[1] - middle[1] + (swung[1] - middle[1])).abs() < 1e-9);
    // the letters of a text type, that follow when it changes
    let head = |size: f64, family: &str| crate::document::TextType { name: "Head".into(), size, face: crate::typeface::Face { family: family.into(), ..Default::default() }, align: crate::document::Align::Center };
    app.document.set_text_type(head(0.005, "Arial"));
    edit(&mut app, C::TextType(Some("Head".into())));
    let letters = |app: &App| { let n = &app.document.view_tags(&plan)[0]; (n.size, n.face.family.to_string()) };
    assert_eq!(letters(&app), (0.005, "Arial".into()));
    app.document.set_text_type(head(0.007, "Georgia"));
    app.tag_plans();
    assert_eq!(letters(&app), (0.007, "Georgia".into()));
    // a height typed is its own again
    edit(&mut app, C::Typed(LabelTypeText::Size, "3".into()));
    assert_eq!(letters(&app), (0.003, String::new()));
}

#[test]
fn a_label_says_the_top_of_steel_of_a_beam() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    let beam = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 6.0, 3.0), end: DVec3::new(5.0, 6.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.2 }, roll: 0.0, role: Default::default() });
    let id = app.add_element("Beam", None, beam).unwrap();
    let mut e = app.modeller.model.get(id).unwrap().clone();
    app.document.set_label_type(LabelType { name: "Top".into(), fields: vec![LabelField::TopOfSteel], prefix: "b.k.st. ".into(), suffix: String::new(), frame: bim_library::annotate::Frame::None, leader: false, ..height_type() });
    assert!(app.label_element(&plan, id, "Top"));
    // no steel: it has nothing to say
    assert!(said(&app, &plan).iter().all(|(t, _)| !t.contains("b.k.st.")));
    e.grade = Some("S235".into());
    app.modeller.model.replace(e).unwrap();
    app.tag_plans();
    assert!(said(&app, &plan).iter().any(|(t, _)| t == "b.k.st. +3.100"), "{:?}", said(&app, &plan));
}

/// A structural plan with a steel beam (HEA 200, S355), a timber one and a pile, and the two beams.
fn framed_plan() -> (App, String, [ElementId; 2]) {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    let level = app.document.levels()[0].path.clone();
    let linear = |start: DVec3, end: DVec3, profile: bim_core::ProfileDef| bim_core::Shape::Linear(bim_core::LinearDef { start, end, profile, roll: 0.0, role: Default::default() });
    let steel = app.add_element("Beam", Some(level.clone()), linear(DVec3::new(0.0, 0.0, 3.0), DVec3::new(6.0, 0.0, 3.0), bim_core::ProfileDef::steel("HEA 200").unwrap())).unwrap();
    let timber = app.add_element("Joist", Some(level.clone()), linear(DVec3::new(0.0, 4.0, 3.0), DVec3::new(6.0, 4.0, 3.0), bim_core::ProfileDef::Rectangle { width: 0.1, height: 0.25 })).unwrap();
    app.add_element("Pile", Some(level.clone()), linear(DVec3::new(3.0, 8.0, -18.0), DVec3::new(3.0, 8.0, -1.0), bim_core::ProfileDef::Circle { diameter: 0.3 })).unwrap();
    let mut e = app.modeller.model.get(steel).unwrap().clone();
    e.grade = Some("S355".into());
    app.modeller.model.replace(e).unwrap();
    app.show_modelled();
    let plan = app.document.add_plan_of(&level, crate::document::PlanKind::Structural, "structure").unwrap();
    app.tag_plans();
    app.keep_model_history();
    (app, plan, [steel, timber])
}

/// What plan `plan` says with `part` in it.
fn saying(app: &App, plan: &str, part: &str) -> Vec<String> {
    said(app, plan).into_iter().map(|(t, _)| t).filter(|t| t.contains(part)).collect()
}

#[test]
fn a_member_with_a_label_is_not_named_by_the_plan_as_well() {
    let (mut app, plan, [steel, timber]) = framed_plan();
    let own = saying(&app, &plan, "HEA 200");
    assert!(own.len() == 1 && saying(&app, &plan, "100×250").len() == 1, "{:?}", said(&app, &plan));
    // labelled by hand: said once, with the top of its steel; the other beam as it was
    assert!(app.label_element(&plan, steel, "Profile"));
    assert_eq!(saying(&app, &plan, "HEA 200"), ["HEA 200 S355 +3.095"]);
    assert_eq!(saying(&app, &plan, "100×250").len(), 1);
    // the label taken off: the plan names it again
    let _ = app.update(Message::ChangeLabel(plan.as_str().into(), 0, crate::app::LabelChange::Remove));
    assert_eq!(saying(&app, &plan, "HEA 200"), own);
    // a label with nothing to say of its member leaves that to the plan
    app.document.set_label_type(LabelType { name: "Top".into(), fields: vec![LabelField::TopOfSteel], ..height_type() });
    assert!(app.label_element(&plan, timber, "Top"));
    assert_eq!(saying(&app, &plan, "100×250").len(), 1, "{:?}", said(&app, &plan));
}

#[test]
fn a_drawing_set_on_a_structural_plan_says_every_beam_once_and_leaves_the_piles_their_numbers() {
    use crate::document::AnnotateMode;
    use crate::drawing::view_look::{ClassPart, Field};
    let (mut app, plan, _) = framed_plan();
    // the pile as it is, so that its number is a text among those of the members
    let _ = app.update(Message::ViewLook(plan.as_str().into(), Field::Class("IfcPile".into(), ClassPart::Drawn), "geometry".into()));
    let numbers = |app: &App| said(app, &plan).iter().filter(|(t, _)| t == "1").count();
    assert_eq!(numbers(&app), 1, "{:?}", said(&app, &plan));
    assert!(app.follow_drawing_set(&plan, Some("structural-plan-100"), AnnotateMode::Auto));
    let once = |app: &App| {
        let steel = saying(app, &plan, "HEA 200");
        assert!(steel.len() == 1 && steel[0].ends_with("HEA 200 S355 +3.095"), "{steel:?}");
        assert_eq!(saying(app, &plan, "100×250").len(), 1, "{:?}", said(app, &plan));
        assert_eq!(numbers(app), 1, "{:?}", said(app, &plan));
    };
    once(&app);
    // a beam made later gets its label by itself, and that alone
    let level = app.document.levels()[0].path.clone();
    let shape = bim_core::Shape::Linear(bim_core::LinearDef { start: DVec3::new(0.0, 2.0, 3.0), end: DVec3::new(6.0, 2.0, 3.0), profile: bim_core::ProfileDef::steel("IPE 300").unwrap(), roll: 0.0, role: Default::default() });
    app.add_element("Beam", Some(level), shape).unwrap();
    app.tag_plans();
    assert_eq!(saying(&app, &plan, "IPE 300").len(), 1, "{:?}", said(&app, &plan));
    once(&app);
}

#[test]
fn a_picked_label_is_changed_in_the_panel_and_a_value_typed_in_it_changes_its_element() {
    use crate::app::marks::MarkPick;
    use crate::app::LabelChange as C;
    let (mut app, plan) = super::dim_refs::dimensioned();
    app.document.set_label_type(height_type());
    assert!(app.label_element(&plan, ElementId(2), "Height"));
    app.keep_model_history();
    app.open_plan(&plan);
    app.annotates = true;
    // the label is the only text on the plan
    assert_eq!(app.document.label_of_text(&plan, 0), Some(0));
    app.pick_mark(Some(MarkPick::Note(0)));
    let send = |app: &mut App, change: C| { let _ = app.update(Message::ChangeLabel(plan.clone(), 0, change)); };
    send(&mut app, C::Leader(Some(false)));
    send(&mut app, C::Turn(Some(1.0)));
    let label = app.document.view_labels(&plan)[0].clone();
    assert_eq!((label.leader, label.angle), (Some(false), Some(1.0)));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.view_labels(&plan)[0].angle, None, "one step back");
    // the leader pulled to a place of the view: it ends there, and goes along with the wall
    send(&mut app, C::Point([2.5, 0.75]));
    let ends = |app: &App| app.document.plan(&plan).unwrap().symbols.last().unwrap()[1];
    assert!((glam::DVec2::from(ends(&app)) - glam::DVec2::new(2.5, 0.75)).length() < 1e-9, "{:?}", ends(&app));
    let before = app.document.view_labels(&plan)[0].clone();
    assert_eq!((before.leader, before.tip.is_some()), (Some(true), true));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.view_labels(&plan)[0].tip, None, "one step back");
    // the height typed in the label makes the wall as high
    assert!(app.label_values(&plan, 0).iter().any(|(f, v)| *f == LabelField::Height && v.starts_with('3')));
    send(&mut app, C::Value(LabelField::Height, "3.4".into()));
    assert!(said(&app, &plan)[0].0.contains("3.40"), "{:?}", said(&app, &plan));
    // Delete takes the label off, not the wall
    app.pick_mark(Some(MarkPick::Note(0)));
    assert!(app.remove_marks_picked());
    assert!(app.document.view_labels(&plan).is_empty() && app.modeller.model.get(ElementId(2)).is_some());
}

#[test]
fn a_label_says_the_area_the_material_and_any_property_of_its_element() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    let fields = vec![LabelField::Area, LabelField::Property("Base element".into()), LabelField::Property("No such".into())];
    assert_eq!(fields.iter().map(|f| LabelField::from_key(&f.key()).unwrap()).collect::<Vec<_>>(), fields, "the file gives them back");
    app.document.set_label_type(LabelType { fields, separator: " | ".into(), prefix: String::new(), suffix: String::new(), ..height_type() });
    assert!(app.label_element(&plan, ElementId(2), "Height"));
    let e = app.modeller.model.get(ElementId(2)).unwrap().clone();
    let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start, end, height, .. }, .. }) = &e.shape else { panic!() };
    assert_eq!(said(&app, &plan)[0].0, format!("{:.2} m² | {}", start.distance(*end) * height, e.base().name()));
    // its type's material, from the library
    let build_up = app.library.buildups.iter().find(|b| b.role == bim_library::Role::Wall && b.layers.len() == 1).expect("a wall of one layer").clone();
    let named = app.library.material(&build_up.layers[0].material).unwrap().name(bim_library::Lang::En).to_string();
    let mut wall = e;
    if let bim_core::Shape::Planar(p) = &mut wall.shape {
        p.build_up = Some(bim_core::BuildUpDef { id: build_up.id.clone(), layers: vec![bim_core::LayerDef { material: build_up.layers[0].material.clone(), thickness: 0.2, cavity: false }] });
    }
    app.modeller.model.replace(wall).unwrap();
    app.document.set_label_type(LabelType { fields: vec![LabelField::Material], prefix: String::new(), suffix: String::new(), ..height_type() });
    app.show_modelled();
    assert_eq!(said(&app, &plan)[0].0, named);
}

#[test]
fn a_label_whose_element_is_gone_says_so_and_is_whole_again_when_it_comes_back() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    assert!(app.label_element(&plan, ElementId(2), "Name and level"));
    app.keep_model_history();
    let name = format!("{} {}", wall_name(&app, 2), app.document.levels()[0].name);
    assert_eq!(said(&app, &plan)[0].0, name);
    app.select_modelled(ElementId(2));
    let _ = app.update(Message::DeletePicked);
    assert_eq!(said(&app, &plan)[0].0, format!("{}{name}", suite_modeller::labels::GONE));
    let _ = app.update(Message::Undo);
    assert_eq!(said(&app, &plan)[0].0, name);
}

#[test]
fn all_the_elements_of_a_kind_in_the_view_are_labelled_at_once_and_only_once() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    assert_eq!(app.label_kind(&plan, ElementId(1), "Name and level"), 2, "both walls");
    assert_eq!(said(&app, &plan).len(), 2);
    assert_eq!(app.label_kind(&plan, ElementId(1), "Name and level"), 0, "they have one already");
    // and the labels are in the file
    let nodes: Vec<(String, serde_json::Value)> = app.document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    assert!(nodes.iter().any(|(_, a)| a["o3v::view::plan"]["labels"].as_array().is_some_and(|l| l.len() == 2)));
}

#[test]
fn a_label_type_is_changed_in_the_pane_and_its_labels_follow_a_step_at_a_time() {
    use crate::app::drawings::label_types::{LabelTypeChange as C, LabelTypeText as T};
    use crate::app::marks::MarkPick;
    use bim_library::annotate::{Frame, Place};
    let (mut app, plan) = super::dim_refs::dimensioned();
    for id in [1, 2] {
        assert!(app.label_element(&plan, ElementId(id), "Name and level"));
    }
    app.keep_model_history();
    app.open_plan(&plan);
    app.annotates = true;
    app.pick_mark(Some(MarkPick::Note(0)));
    assert_eq!(app.picked_label(), Some((plan.to_string(), 0)));
    let send = |app: &mut App, name: &str, change: C| { let _ = app.update(Message::EditLabelType(name.into(), change)); };
    send(&mut app, "Name and level", C::Typed(T::Prefix, "<".into()));
    send(&mut app, "Name and level", C::Add(LabelField::Text("d=".into())));
    assert!(said(&app, &plan).iter().all(|(t, _)| t.starts_with('<') && t.ends_with("d=")), "{:?}", said(&app, &plan));
    // the name typed letter by letter is one step, and the labels stay of it
    for name in ["Wal", "Wall"] {
        let now = app.document.view_labels(&plan)[0].ty.clone();
        send(&mut app, &now, C::Typed(T::Name, name.into()));
    }
    assert!(app.document.view_labels(&plan).iter().all(|l| l.ty == "Wall"));
    let _ = app.update(Message::Undo);
    assert!(app.document.view_labels(&plan).iter().all(|l| l.ty == "Name and level"));
    let _ = app.update(Message::Undo);
    assert!(said(&app, &plan).iter().all(|(t, _)| t.starts_with('<') && !t.ends_with("d=")));
    // one like it for the label picked alone
    app.pick_mark(Some(MarkPick::Note(0)));
    send(&mut app, "Name and level", C::Copy);
    send(&mut app, "Name and level (2)", C::Frame(Frame::Circle));
    send(&mut app, "Name and level (2)", C::Place(Place::Right));
    assert_eq!(app.document.view_labels(&plan).iter().map(|l| l.ty.as_str()).collect::<Vec<_>>(), ["Name and level (2)", "Name and level"]);
    assert_eq!(app.document.label_type("Name and level").unwrap().frame, Frame::None);
    assert_eq!(app.document.plan(&plan).unwrap().symbols.len(), 32, "a circle round the one");
    let _ = app.label_type_rows("Name and level (2)", app.theme.palette(), openaec_ui::Language::English);
}

#[test]
fn a_section_labels_the_walls_it_cuts_and_its_labels_move_and_are_kept() {
    let (mut app, _) = super::dim_refs::dimensioned();
    // across both walls (at y 0 and y 3), looking along them
    let section: std::sync::Arc<str> = app.document.add_section_of(crate::document::SectionKind::Section, "A", [2.0, -1.0], [2.0, 5.0], 1.0).unwrap().into();
    app.keep_model_history();
    app.annotates = true;
    let _ = app.update(Message::LabelType("Name and level".into()));
    let _ = app.update(Message::LabelTool(Some(false)));
    // between the walls stands nothing; at u 4 the second wall is cut
    let _ = app.update(Message::LabelAt(section.clone(), [2.5, 1.5]));
    assert!(app.document.view_labels(&section).is_empty());
    let _ = app.update(Message::LabelAt(section.clone(), [4.0, 1.0]));
    assert_eq!(app.document.view_labels(&section).iter().map(|l| l.element).collect::<Vec<_>>(), [2]);
    let at = app.document.view_tags(&section)[0].at;
    assert!((at[0] - 4.0).abs() < 1e-6 && at[1] > 1.0 && at[1] < 3.0, "at the middle of the wall: {at:?}");
    // it is picked, dragged and put back as one step
    assert_eq!(app.document.label_of_text(&section, 0), Some(0));
    let _ = app.update(Message::MoveNote(section.clone(), 0, [4.5, at[1]]));
    assert!((app.document.view_tags(&section)[0].at[0] - 4.5).abs() < 1e-6);
    let _ = app.update(Message::Undo);
    assert!((app.document.view_tags(&section)[0].at[0] - 4.0).abs() < 1e-6);
    // all of its kind: the other wall it cuts too
    let _ = app.update(Message::LabelTool(Some(true)));
    let _ = app.update(Message::LabelAt(section.clone(), [4.0, 1.0]));
    assert_eq!(app.document.view_labels(&section).len(), 2);
    // kept in the file
    let nodes: Vec<(String, serde_json::Value)> = app.document.ifcx_drawing_nodes().into_iter().map(|n| (n["path"].as_str().unwrap().to_string(), n["attributes"].clone())).collect();
    assert!(nodes.iter().any(|(_, a)| a["o3v::view::section"]["labels"].as_array().is_some_and(|l| l.len() == 2)));
    // the wall gone: its label says so
    let _ = app.modeller.model.remove(ElementId(2));
    app.tag_plans();
    assert!(app.document.view_tags(&section).iter().any(|n| n.text.starts_with(suite_modeller::labels::GONE)));
}

#[test]
fn the_label_tool_labels_the_element_clicked_or_all_of_its_kind() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    let count = |app: &App| app.document.view_labels(&plan).len();
    // nothing happens while the tool is off, or where nothing stands
    let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 3.0]));
    assert_eq!(count(&app), 0);
    let _ = app.update(Message::LabelTool(Some(false)));
    let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 1.5]));
    assert_eq!(count(&app), 0, "the space between the walls is no element");
    // on the second wall (3 m up): that wall alone, with the type chosen
    let _ = app.update(Message::LabelType("Name and level".into()));
    let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 3.0]));
    assert_eq!(app.document.view_labels(&plan).iter().map(|l| (l.element, l.ty.as_str())).collect::<Vec<_>>(), [(2, "Name and level")]);
    // the tool of all of a kind: the other wall too, the first one not twice
    let _ = app.update(Message::LabelTool(Some(true)));
    assert_eq!(app.label_tool, Some(true));
    let _ = app.update(Message::LabelAt(plan.clone(), [2.0, 3.0]));
    assert_eq!(count(&app), 2);
    // the same mode again switches the tool off
    let _ = app.update(Message::LabelTool(Some(true)));
    assert_eq!(app.label_tool, None);
}

#[test]
fn a_label_is_moved_turned_and_given_a_leader_and_a_value_typed_in_it_changes_the_element() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    app.document.set_label_type(height_type());
    assert!(app.label_element(&plan, ElementId(2), "Height"));
    let first = said(&app, &plan)[0].1;
    // moved half a metre along x and a quarter up: the text went with it, the frame too
    assert!(app.move_label(&plan, 0, [0.5, 0.25]));
    let moved = said(&app, &plan)[0].1;
    assert!((moved[0] - first[0] - 0.5).abs() < 1e-9 && (moved[1] - first[1] - 0.25).abs() < 1e-9, "{first:?} {moved:?}");
    // turned a quarter: the text says so
    assert!(app.turn_label(&plan, 0, std::f64::consts::FRAC_PI_2));
    assert!((app.document.view_tags(&plan)[0].angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    // the leader of its type taken off: the frame's four lines stay
    assert!(app.set_label_leader(&plan, 0, Some(false)));
    assert_eq!(app.document.plan(&plan).unwrap().symbols.len(), 4);
    assert!(!app.move_label(&plan, 3, [1.0, 0.0]), "no such label");
    // the height typed in the label is the wall's height; what is only worked out (the level) is not changeable
    assert!(app.edit_label_value(&plan, 0, LabelField::Height, "3.7".into()));
    assert!((suite_modeller::shape_handles::stands(&app.modeller.model.get(ElementId(2)).unwrap().shape_in_project(&app.modeller.model.grid)).unwrap().1 - 3.7).abs() < 1e-9);
    assert!(said(&app, &plan)[0].0.ends_with("h=3.70 m]"), "{:?}", said(&app, &plan));
    assert!(!app.edit_label_value(&plan, 0, LabelField::Level, "Roof".into()));
    assert!(!app.edit_label_value(&plan, 0, LabelField::Height, "tall".into()), "not a number");
}


fn plain_wall(from: (f64, f64), to: (f64, f64)) -> bim_core::Shape {
    bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { start: glam::DVec2::new(from.0, from.1), end: glam::DVec2::new(to.0, to.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
}

fn by_rule(app: &App, plan: &str) -> Vec<(u64, Option<String>)> {
    app.document.view_labels(plan).iter().map(|l| (l.element, l.rule.clone())).collect()
}

#[test]
fn a_floor_is_made_a_roof_from_the_pane_as_the_same_element_in_one_step() {
    let (mut app, _) = super::dim_refs::dimensioned();
    let form = bim_core::element::PlanarForm::Slab { outline: vec![glam::DVec2::ZERO, glam::DVec2::new(4.0, 0.0), glam::DVec2::new(4.0, 3.0), glam::DVec2::new(0.0, 3.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: bim_core::SlabRole::Floor, slope: None };
    let id = app.add_element("Slab", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(id);
    let class = |app: &App| app.modeller.model.get(id).unwrap().class();
    assert_eq!(class(&app), "IfcSlab");
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Roof").is_ok() && ui.find("Ceiling").is_ok(), "the kinds are offered in the pane");
    drop(ui);
    let count = app.modeller.model.iter().count();
    let _ = app.update(crate::app::Message::SlabRole(bim_core::SlabRole::Roof));
    assert_eq!((class(&app), app.modeller.model.iter().count()), ("IfcRoof", count), "the same element, not made again");
    assert_eq!(app.selected_modelled(), vec![id]);
    let _ = app.update(crate::app::Message::Undo);
    assert_eq!(class(&app), "IfcSlab", "one step");
}

#[test]
fn a_wall_is_held_up_to_the_roof_above_from_the_pane_and_let_go_in_one_step_each() {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    let wall = app.add_element("Wall", None, plain_wall((0.0, 1.0), (4.0, 1.0))).unwrap();
    let form = bim_core::element::PlanarForm::Slab { outline: vec![glam::DVec2::new(-1.0, -1.0), glam::DVec2::new(5.0, -1.0), glam::DVec2::new(5.0, 3.0), glam::DVec2::new(-1.0, 3.0)], holes: Vec::new(), top: 4.0, bulges: Vec::new(), role: bim_core::SlabRole::Roof, slope: None };
    let roof = app.add_element("Roof", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    app.keep_model_history();
    app.select_modelled(wall);
    let state = |app: &App| {
        let e = app.modeller.model.get(wall).unwrap();
        let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { height, .. }, .. }) = &e.shape else { panic!() };
        (e.under, (height * 1000.0).round() / 1000.0)
    };
    assert_eq!(state(&app), (None, 3.0));
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Top up to the roof or floor above").is_ok(), "offered in the pane");
    drop(ui);
    let _ = app.update(crate::app::Message::AttachTop(true));
    assert_eq!(state(&app), (Some(roof), 3.8), "raised to the underside of the roof");
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Let go of the top").is_ok());
    drop(ui);
    let _ = app.update(crate::app::Message::AttachTop(false));
    assert_eq!(state(&app), (None, 3.8));
    let _ = app.update(crate::app::Message::Undo);
    assert_eq!(state(&app), (Some(roof), 3.8), "letting go is one step");
    let _ = app.update(crate::app::Message::Undo);
    assert_eq!(state(&app), (None, 3.0), "holding up is one step");
}

#[test]
fn a_wall_is_put_on_the_floor_below_from_the_pane_and_let_go_in_one_step_each() {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    let form = bim_core::element::PlanarForm::Slab { outline: vec![glam::DVec2::new(-1.0, -1.0), glam::DVec2::new(5.0, -1.0), glam::DVec2::new(5.0, 3.0), glam::DVec2::new(-1.0, 3.0)], holes: Vec::new(), top: -0.5, bulges: Vec::new(), role: Default::default(), slope: None };
    let floor = app.add_element("Floor", None, bim_core::Shape::Planar(bim_core::PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    let wall = app.add_element("Wall", None, plain_wall((0.0, 1.0), (4.0, 1.0))).unwrap();
    app.keep_model_history();
    app.select_modelled(wall);
    let state = |app: &App| {
        let e = app.modeller.model.get(wall).unwrap();
        let bim_core::Shape::Planar(bim_core::PlanarDef { form: bim_core::element::PlanarForm::Wall { base, height, .. }, .. }) = &e.shape else { panic!() };
        (e.on, (base * 1000.0).round() / 1000.0, (height * 1000.0).round() / 1000.0)
    };
    assert_eq!(state(&app), (None, 0.0, 3.0));
    let _ = app.update(crate::app::Message::AttachBase(true));
    assert_eq!(state(&app), (Some(floor), -0.5, 3.5), "down to the floor, its top where it was");
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
    assert!(ui.find("Let go of the foot").is_ok());
    drop(ui);
    let _ = app.update(crate::app::Message::AttachBase(false));
    assert_eq!(state(&app), (None, -0.5, 3.5));
    let _ = app.update(crate::app::Message::Undo);
    let _ = app.update(crate::app::Message::Undo);
    assert_eq!(state(&app), (None, 0.0, 3.0));
}

#[test]
fn applying_a_drawing_set_labels_what_its_rules_speak_of_and_marks_it() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    assert!(app.document.view_labels(&plan).is_empty());
    assert!(!app.follow_drawing_set(&plan, Some("no-such-set"), AnnotateMode::Manual), "a set the library has");
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
    // both walls, by the rule of the wall codes
    assert_eq!(by_rule(&app, &plan), [(1, Some("wall-codes".to_string())), (2, Some("wall-codes".to_string()))]);
    // by hand from now on: a new wall gets nothing until it is asked for
    app.add_element("Wall", None, plain_wall((0.0, 8.0), (6.0, 8.0))).unwrap();
    app.tag_plans();
    assert_eq!(app.document.view_labels(&plan).len(), 2);
    let again = app.apply_drawing_set(&plan);
    assert_eq!((again.added, again.removed), (1, 0), "applying again adds what is new and keeps the rest");
    assert_eq!(app.document.view_labels(&plan).len(), 3);
    // what the user deleted stays off, what was moved stays where it was put
    assert!(app.document.remove_label(&plan, 0));
    assert!(app.move_label(&plan, 0, [0.5, 0.0]));
    let moved = app.document.view_labels(&plan)[0].clone();
    let third = app.apply_drawing_set(&plan);
    assert_eq!((third.added, third.removed), (0, 0));
    assert_eq!(app.document.view_labels(&plan)[0], moved);
    assert!(app.document.view_labels(&plan).iter().all(|l| l.element != 1));
    // a wall that is gone takes its label of the rule with it, but a moved one stays
    let id = bim_core::ElementId(3);
    app.modeller.model.remove(id);
    let after = app.apply_drawing_set(&plan);
    assert_eq!(after.removed, 1, "{after:?}");
}

#[test]
fn the_dimension_rules_of_a_drawing_set_place_dimensions_that_follow_and_leave_the_users_alone() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    let own = app.document.plan(&plan).unwrap().dimensions.len();
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
    let of = |app: &App, element: u64| app.document.plan(&plan).unwrap().dimensions.iter().filter(|d| d.rule().is_some_and(|m| m.element == element)).cloned().collect::<Vec<_>>();
    // each wall its length, and nothing twice
    let (first, second) = (of(&app, 1), of(&app, 2));
    assert_eq!((first.len(), second.len()), (1, 1), "{first:?} {second:?}");
    assert!((first[0].length() - 6.0).abs() < 1e-9 && first[0].holds_on());
    let again = app.apply_drawing_set(&plan);
    assert_eq!((again.dimensions, again.dimensions_removed), (0, 0));
    // the plan has the dimension of the user and one of each wall
    assert_eq!(app.document.plan(&plan).unwrap().dimensions.len(), own + 2);
    // taken off by the user: it does not come back
    let at = app.document.plan(&plan).unwrap().dimensions.iter().position(|d| d.rule().is_some_and(|m| m.element == 1)).unwrap();
    assert!(app.document.remove_dimension(&plan, at));
    app.apply_drawing_set(&plan);
    assert!(of(&app, 1).is_empty());
    // its line moved by the user: it stays where it was put, also when its wall goes
    let at = app.document.plan(&plan).unwrap().dimensions.iter().position(|d| d.rule().is_some_and(|m| m.element == 2)).unwrap();
    app.document.dimension_mut(&plan, at).unwrap().shift_baseline([0.0, 1.5]);
    let moved = of(&app, 2);
    app.apply_drawing_set(&plan);
    assert_eq!(of(&app, 2), moved);
    // marked, so the rules leave it alone from now on
    assert!(moved[0].rule().unwrap().by_hand);
    // a new wall gets its own, and one that is gone takes it along
    app.add_element("Wall", None, plain_wall((0.0, 8.0), (4.0, 8.0))).unwrap();
    assert_eq!(app.apply_drawing_set(&plan).dimensions, 1);
    app.modeller.model.remove(bim_core::ElementId(3));
    assert_eq!(app.apply_drawing_set(&plan).dimensions_removed, 1);
}

#[test]
fn labels_the_rules_place_do_not_lie_over_each_other() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    // a third wall right over the first: its label would stand over the first one's
    app.add_element("Wall", None, plain_wall((0.0, 0.0), (6.0, 0.0))).unwrap();
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
    let labels = app.document.view_labels(&plan).to_vec();
    assert_eq!(labels.len(), 3);
    let nudged: Vec<_> = labels.iter().filter(|l| l.nudge != [0.0, 0.0]).collect();
    assert!(!nudged.is_empty() && nudged.iter().all(|l| l.offset == [0.0, 0.0]), "moved aside by the rules, not by the user: {labels:?}");
    let notes: Vec<_> = app.document.view_tags(&plan).iter().filter(|n| !n.text.is_empty()).map(|n| n.at).collect();
    for (k, a) in notes.iter().enumerate() {
        for b in &notes[k + 1..] {
            assert!(a != b, "two labels in one place: {notes:?}");
        }
    }
}

#[test]
fn labels_the_rules_place_keep_clear_of_a_text_and_of_the_figure_of_a_dimension() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    let path: Arc<str> = Arc::from(&plan[..]);
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
    app.tag_plans();
    let stood = |app: &App| -> Vec<(u64, glam::DVec2)> {
        let labels = app.document.view_labels(&plan);
        labels.iter().map(|l| (l.element, glam::DVec2::from(app.document.view_tags(&plan).iter().find(|n| n.text == l.last && !n.text.is_empty()).unwrap().at))).collect()
    };
    let before = stood(&app);
    // a dimension whose figure falls right on the label of the first wall
    let at = before[0].1;
    let _ = app.update(Message::AddDimension(path, [at.x - 2.0, at.y - 0.9], [at.x + 2.0, at.y - 0.9]));
    app.apply_drawing_set(&plan);
    app.tag_plans();
    let after = stood(&app);
    assert_ne!(before[0].1, after[0].1, "moved off the figure");
    // applied once more: it stays where it is
    app.apply_drawing_set(&plan);
    app.tag_plans();
    assert_eq!(stood(&app), after);
}

#[test]
fn the_label_of_a_door_stands_clear_of_its_leaf_and_swing_with_its_frame_whole() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    let size = glam::DVec3::new(0.93, 0.1, 2.115);
    let door = bim_core::PointDef { at: glam::DVec3::new(3.0, 0.0, 0.0), rotation: 0.0, size, opening: Some(bim_core::OpeningKind::Door), mirrored: false, role: Default::default() };
    let door = app.add_element("Door", None, bim_core::Shape::Point(door)).unwrap();
    app.tag_plans();
    let swing = app.document.plan(&plan).unwrap().symbols.clone();
    assert!(swing.len() > 10, "its leaf and its arc: {}", swing.len());
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Manual));
    app.tag_plans();
    let label = app.document.view_labels(&plan).iter().find(|l| l.element == door.0).expect("a label of the door").clone();
    assert_ne!(label.nudge, [0.0, 0.0], "moved aside");
    let at = app.document.view_tags(&plan).iter().find(|n| n.text == label.last).unwrap().at;
    // (a circle of a good 3 mm on paper round its text)
    for l in &swing {
        for t in 0..=10 {
            let p = glam::DVec2::from(l[0]).lerp(glam::DVec2::from(l[1]), f64::from(t) / 10.0);
            assert!((p - glam::DVec2::from(at)).length() > 0.3, "{p} lies in the label at {at:?}");
        }
    }
}

#[test]
fn a_view_template_carries_the_drawing_set_so_a_new_plan_of_its_kind_is_annotated_when_it_is_made() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    assert!(!app.use_view_template(&plan, "no-such-template"));
    // the template of an architectural plan at 1:100 names its drawing set
    assert!(app.use_view_template(&plan, "floor-plan-ov-100"));
    assert_eq!(app.document.plan(&plan).unwrap().scale, 100.0);
    let follows = app.document.view_annotation(&plan);
    assert_eq!((follows.set.as_deref(), follows.mode), (Some("architectural-plan-100"), AnnotateMode::Manual), "applied once, by hand after");
    assert_eq!(app.document.view_labels(&plan).len(), 2);
    // a template without a drawing set annotates nothing
    let (mut plain, plan) = super::dim_refs::dimensioned();
    assert!(plain.use_view_template(&plan, "floor-plan-vo-200"));
    assert!(plain.document.view_labels(&plan).is_empty() && plain.document.view_annotation(&plan).set.is_none());
}

#[test]
fn a_drawing_set_gives_a_section_level_marks_floor_thicknesses_and_storey_heights() {
    use super::modeller_lib::modelling;
    use crate::document::AnnotateMode;
    use bim_core::{element::PlanarForm, PlanarDef, Shape};
    let mut app = modelling();
    let slab = |top: f64, thick: f64| {
        let outline = [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)].map(|(x, y)| glam::DVec2::new(x, y)).to_vec();
        Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: thick, openings: Vec::new(), build_up: None })
    };
    let low = app.add_element("Slab", None, slab(0.0, 0.2)).unwrap();
    let high = app.add_element("Slab", None, slab(3.0, 0.25)).unwrap();
    let view = app.document.add_section("Section A", [-1.0, 2.0], [7.0, 2.0], 5.0).unwrap();
    assert!(!app.follow_drawing_set(&view, Some("no-such-set"), AnnotateMode::Auto));
    assert!(app.follow_drawing_set(&view, Some("architectural-section-50"), AnnotateMode::Auto));
    let heights = |app: &App| app.document.view_notes(&view).unwrap().iter().filter(|n| n.level).map(|n| (n.at[1], n.text.clone())).collect::<Vec<_>>();
    let thick = |app: &App| app.document.section(&view).unwrap().dimensions.iter().map(|d| (d.length() * 1000.0).round()).collect::<Vec<_>>();
    assert_eq!(heights(&app).iter().map(|h| h.0).collect::<Vec<_>>(), [0.0, 3.0]);
    assert_eq!(thick(&app), [200.0, 250.0]);
    // beside what is drawn, which ends at 7 metres along the section
    assert!(app.document.view_notes(&view).unwrap().iter().all(|n| n.at[0] > 7.0));
    // a floor that goes up takes its mark and its dimension along
    let mut e = app.modeller.model.get(high).unwrap().clone();
    e.shape = slab(3.2, 0.3);
    app.modeller.model.replace(e).unwrap();
    app.tag_plans();
    assert_eq!((heights(&app)[1].0, thick(&app)[1]), (3.2, 300.0));
    // what the user moved stays, what the user took off does not come back
    assert!(app.document.move_note(&view, 1, [9.0, 3.2]) && app.document.remove_note(&view, 0));
    app.tag_plans();
    let marks = app.document.view_notes(&view).unwrap();
    assert_eq!((marks.len(), marks[0].at), (1, [9.0, 3.2]));
    app.modeller.model.remove(low);
    app.tag_plans();
    assert_eq!(thick(&app), [300.0]);
}

#[test]
fn a_drawing_set_gives_a_section_the_heights_of_openings_and_the_places_between_the_grids() {
    use super::modeller_lib::modelling;
    use bim_core::Shape;
    use bim_library::annotate::{Gives, Measure};
    let mut app = modelling();
    let mut wall = plain_wall((0.0, 0.0), (6.0, 0.0));
    if let Shape::Planar(p) = &mut wall {
        let window = |along: f64, sill: f64| bim_core::Opening { along, sill, width: 1.0, height: 1.5, framing: None };
        p.openings = vec![window(1.0, 0.9), window(3.0, 0.9)];
    }
    let wall = app.add_element("Wall", None, wall).unwrap();
    for x in [-1.0, 7.0] {
        app.modeller.model.add_grid(glam::DVec2::new(x, -3.0), glam::DVec2::new(x, 3.0)).unwrap();
    }
    // a wall across the section, 2 m from the one line and 6 m from the other
    let cross = app.add_element("Wall", None, plain_wall((1.0, -1.5), (1.0, -0.5))).unwrap();
    let set = |chain: bool| {
        let mut set = app.library.drawing_sets.iter().find(|s| s.key == "architectural-section-50").unwrap().clone();
        let mut rule = set.rules[0].clone();
        rule.filter = Default::default();
        set.rules = [("heights", Measure::Openings), ("grids", Measure::Grids)].map(|(key, measure)| bim_library::annotate::Rule { key: key.into(), gives: Gives::Dimension { measure, chain }, ..rule.clone() }).to_vec();
        set
    };
    let (each, whole) = (set(false), set(true));
    // it looks at the wall from the south
    let view = app.document.add_section("Section A", [-2.0, -2.0], [8.0, -2.0], 5.0).unwrap();
    let made = |app: &App| app.document.section(&view).unwrap().dimensions.iter().map(|d| (d.rule().unwrap().element, d.intervals().map(|(_, [a, b])| ((b[0] - a[0]).hypot(b[1] - a[1]) * 1000.0).round()).collect::<Vec<_>>())).collect::<Vec<_>>();
    assert_eq!(app.apply_section_rules(&view, &each).0, 2, "windows alike give one, what runs along the section no place: {:?}", made(&app));
    assert_eq!(made(&app), [(wall.0, vec![1500.0]), (cross.0, vec![2000.0])]);
    app.apply_section_rules(&view, &whole);
    assert_eq!(made(&app), [(wall.0, vec![900.0, 1500.0, 600.0]), (cross.0, vec![6000.0, 2000.0])]);
    // the line of the one stands under the wall
    let d = &app.document.section(&view).unwrap().dimensions[1];
    assert!(d.from[0] > d.to[0] && d.holds_on(), "{d:?}");
}

#[test]
fn a_view_set_to_follow_automatically_is_annotated_again_after_a_change_and_once_is_by_hand_after() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = super::dim_refs::dimensioned();
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Auto));
    app.add_element("Wall", None, plain_wall((0.0, 8.0), (6.0, 8.0))).unwrap();
    app.tag_plans();
    assert_eq!(app.document.view_labels(&plan).len(), 3, "automatic: the new wall is labelled by itself");
    assert_eq!(app.document.view_annotation(&plan).mode, AnnotateMode::Auto);
    // once: applied now, by hand from then on
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Once));
    assert_eq!(app.document.view_annotation(&plan).mode, AnnotateMode::Manual);
    app.add_element("Wall", None, plain_wall((0.0, 10.0), (6.0, 10.0))).unwrap();
    app.tag_plans();
    assert_eq!(app.document.view_labels(&plan).len(), 3);
    // a view that follows none is left alone
    assert!(app.follow_drawing_set(&plan, None, AnnotateMode::Manual));
    assert_eq!(app.document.view_annotation(&plan).set, None);
}
#[test]
fn the_label_types_of_a_drawing_set_of_the_library_become_the_documents() {
    let (mut app, plan) = super::dim_refs::dimensioned();
    // the structural set of the library: its member label says name, profile, grade and top of steel, along the member
    let set = app.library.drawing_sets.iter().find(|s| s.labels.iter().any(|l| l.key == "member")).expect("a set with a member label").key.clone();
    assert!(app.use_drawing_set_labels(&set, bim_library::Lang::En) > 0);
    let ty = app.document.label_type("profile").expect("named after the set's own name for it");
    assert_eq!(ty.fields, [LabelField::Name, LabelField::Profile, LabelField::Grade, LabelField::TopOfSteel]);
    assert_eq!((ty.place, ty.frame, ty.leader), (bim_library::annotate::Place::Along, bim_library::annotate::Frame::None, false));
    assert!((ty.size - 0.0025).abs() < 1e-12);
    // a wall's type and thickness with a fixed text read from the wall
    let slab = app.library.drawing_sets.iter().flat_map(|s| &s.labels).find(|l| l.key == "slab").expect("a slab label").clone();
    app.document.set_label_type(suite_modeller::labels::from_drawing_set(&slab, "Slab"));
    assert!(app.label_element(&plan, ElementId(1), "Slab"));
    let said = said(&app, &plan);
    assert!(said[0].0.contains(" d= ") && said[0].0.chars().last().is_some_and(|c| c.is_ascii_digit()), "{said:?}");
}

/// Two rooms of 4 × 4 m beside each other, and a floor plan of their level.
fn two_rooms() -> (App, String) {
    let mut app = super::modeller_lib::modelling();
    app.modeller.in_modeller = true;
    for run in [&[(0.0, 0.0), (8.0, 0.0), (8.0, 4.0), (0.0, 4.0), (0.0, 0.0)][..], &[(4.0, 0.0), (4.0, 4.0)][..]] {
        app.set_model_tool(Some((ModelTool::Wall, "Wall")));
        run.iter().for_each(|(x, y)| super::modeller_lib::click(&mut app, *x, *y));
        app.set_model_tool(None);
    }
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    app.tag_plans();
    app.keep_model_history();
    (app, plan)
}

#[test]
fn a_room_has_a_label_of_its_own_that_reads_its_name_and_area() {
    let (mut app, plan) = two_rooms();
    let texts = |app: &App| said(app, &plan).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    assert_eq!(texts(&app), ["Space 1", "14.44 m²", "Space 2", "14.44 m²"]);
    let view: Arc<str> = plan.as_str().into();
    let _ = app.update(Message::LabelTool(Some(false)));
    let _ = app.update(Message::LabelType("Profile".into()));
    let _ = app.update(Message::LabelAt(view.clone(), [1.0, 1.0]));
    // a profile says nothing of a room: it gets the label for rooms, in place of the plan's own text
    assert_eq!(app.document.view_labels(&plan).iter().map(|l| l.ty.as_str()).collect::<Vec<_>>(), [LabelType::ROOM]);
    assert_eq!(texts(&app), ["Space 2", "14.44 m²", "Space 1\n14.44 m²"]);
    // the same room again: it has one
    let _ = app.update(Message::LabelAt(view.clone(), [3.0, 3.0]));
    assert_eq!(app.document.view_labels(&plan).len(), 1);
    // every room of the plan at once, in one step
    let _ = app.update(Message::LabelTool(Some(true)));
    let _ = app.update(Message::LabelAt(view.clone(), [1.0, 1.0]));
    assert_eq!(texts(&app), ["Space 1\n14.44 m²", "Space 2\n14.44 m²"]);
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.view_labels(&plan).len(), 1);
    let _ = app.update(Message::LabelTool(None));
    // it is moved as any label, and a name typed in it is the room's
    let at = said(&app, &plan)[2].1;
    let _ = app.update(Message::MoveNote(view.clone(), 2, [at[0] + 0.5, at[1]]));
    assert!((said(&app, &plan)[2].1[0] - at[0] - 0.5).abs() < 1e-9);
    assert_eq!(app.label_values(&plan, 0), [(LabelField::Name, "Space 1".to_string())]);
    let _ = app.update(Message::ChangeLabel(view.clone(), 0, crate::app::LabelChange::Value(LabelField::Name, "Kitchen".into())));
    assert_eq!(app.spaces()[0].name, "Kitchen");
    assert_eq!(texts(&app)[2], "Kitchen\n14.44 m²");
    // it follows the walls: the one between the rooms a metre to the right
    app.transform_elements(&[ElementId(5)], &Map::Shift(DVec3::new(1.0, 0.0, 0.0)), false);
    assert_eq!(texts(&app)[2], "Kitchen\n18.24 m²");
    // taken off, the plan says the room itself again
    let _ = app.update(Message::ChangeLabel(view, 0, crate::app::LabelChange::Remove));
    assert_eq!(texts(&app)[..2], ["Kitchen", "18.24 m²"]);
}

#[test]
fn the_labels_of_rooms_go_to_ifc_as_annotations_of_their_spaces() {
    let (mut app, plan) = two_rooms();
    app.name_space(1, "Kitchen");
    let _ = app.update(Message::LabelTool(Some(true)));
    let _ = app.update(Message::LabelAt(plan.as_str().into(), [1.0, 1.0]));
    let ifc = String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "rooms.ifc").unwrap()).unwrap();
    // each says what the label says, and is assigned to the space of that name
    let entity = |line: &str| line.split('=').next().unwrap().to_string();
    let named = |class: &str, name: &str| entity(ifc.lines().find(|l| l.contains(&format!("={class}(")) && l.contains(&format!(",'{name}"))).unwrap_or_else(|| panic!("{class} {name}")));
    for room in ["Space 1", "Kitchen"] {
        let end = format!("({}),$,{});", named("IFCANNOTATION", room), named("IFCSPACE", room));
        assert!(ifc.lines().any(|l| l.contains("=IFCRELASSIGNSTOPRODUCT(") && l.ends_with(&end)), "{room}: {end}");
    }
    assert_eq!(ifc.matches("=IFCANNOTATION(").count(), 2);
}

/// What the pane says while the label tool is on.
#[test]
fn the_label_tool_says_that_a_plan_labels_its_rooms_too() {
    use openaec_ui::Language::English;
    let (mut app, plan) = two_rooms();
    let _ = app.update(Message::OpenPlan(plan.as_str().into()));
    let mut ui = |all: bool, said: &str| {
        let _ = app.update(Message::LabelTool(None));
        let _ = app.update(Message::LabelTool(Some(all)));
        let rows = app.view_mark_properties(app.theme.palette(), English).expect("the options of the tool");
        assert!(crate::app::test_ui_of(iced::Size::new(400.0, 1200.0), rows).find(said).is_ok(), "{said}");
    };
    ui(false, "Click the element or the room to label. Esc stops.");
    ui(true, "Click an element or a room: everything of its kind in this view gets a label. Esc stops.");
}

#[test]
fn the_rule_for_rooms_of_a_drawing_set_labels_the_rooms_its_walls_close_in() {
    use crate::document::AnnotateMode;
    let (mut app, plan) = two_rooms();
    let of_rooms = |app: &App| app.document.view_labels(&plan).iter().filter(|l| l.room.is_some()).map(|l| (l.rule.clone().unwrap_or_default(), l.last.clone())).collect::<Vec<_>>();
    let label = |name: &str| ("rooms".to_string(), format!("{name} 14.44 m²"));
    assert!(app.follow_drawing_set(&plan, Some("architectural-plan-100"), AnnotateMode::Auto));
    assert_eq!(of_rooms(&app), [label("Space 1"), label("Space 2")]);
    // the plan says them no second time by itself
    let named = |app: &App, name: &str| said(app, &plan).iter().filter(|(t, _)| t.starts_with(name)).count();
    assert_eq!((named(&app, "Space 1"), named(&app, "14.44")), (1, 0), "{:?}", said(&app, &plan));
    // one the user took off stays off, and the plan says that room by itself again
    let first = app.document.view_labels(&plan).iter().position(|l| l.last.starts_with("Space 1")).unwrap();
    let _ = app.update(Message::ChangeLabel(plan.as_str().into(), first, crate::app::LabelChange::Remove));
    app.tag_plans();
    assert_eq!(of_rooms(&app), [label("Space 2")]);
    assert_eq!((named(&app, "Space 1"), named(&app, "14.44")), (1, 1));
    // a wall more makes two rooms of one: the new one is labelled by itself, and nothing twice
    app.set_model_tool(Some((ModelTool::Wall, "Wall")));
    super::modeller_lib::click(&mut app, 4.0, 2.0);
    super::modeller_lib::click(&mut app, 8.0, 2.0);
    app.set_model_tool(None);
    assert_eq!(app.spaces().len(), 3);
    assert_eq!(of_rooms(&app).len(), 2, "{:?}", of_rooms(&app));
    // the rule off: its labels go
    app.library.drawing_set_mut("architectural-plan-100").unwrap().rules.iter_mut().find(|r| r.key == "rooms").unwrap().off = true;
    app.tag_plans();
    assert!(of_rooms(&app).is_empty());
    assert_eq!(said(&app, &plan).iter().filter(|(t, _)| t.ends_with(" m²")).count(), 3, "the plan says its rooms by itself: {:?}", said(&app, &plan));
}

#[test]
fn the_rule_for_rooms_labels_those_a_section_cuts() {
    use crate::document::AnnotateMode;
    let (mut app, _) = two_rooms();
    let section = app.document.add_section("Section A", [-1.0, 2.0], [9.0, 2.0], 5.0).unwrap();
    let outside = app.document.add_section("Section B", [-1.0, 9.0], [9.0, 9.0], 5.0).unwrap();
    let of_rooms = |app: &App, view: &str| app.document.view_labels(view).iter().filter(|l| l.room.is_some()).map(|l| l.last.clone()).collect::<Vec<_>>();
    for view in [&section, &outside] {
        assert!(app.follow_drawing_set(view, Some("architectural-section-50"), AnnotateMode::Auto));
    }
    assert_eq!(of_rooms(&app, &section), ["Space 1 14.44 m²", "Space 2 14.44 m²"]);
    assert!(of_rooms(&app, &outside).is_empty(), "it cuts no room");
    // each in the middle of its room as the section shows it: along the line, and up
    let stands: Vec<_> = app.document.view_labels(&section).iter().filter_map(|l| l.room).collect();
    let middle = suite_modeller::spaces::SPACE_HEIGHT / 2.0;
    assert!(stands.iter().zip([[3.0, middle], [7.0, middle]]).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6), "{stands:?}");
    // a name typed in it is the room's, and the file says the label of its space
    let at = |app: &App, name: &str| app.document.view_labels(&section).iter().position(|l| l.last.starts_with(name)).unwrap();
    let second = at(&app, "Space 2");
    let _ = app.update(Message::ChangeLabel(section.as_str().into(), second, crate::app::LabelChange::Value(LabelField::Name, "Kitchen".into())));
    assert_eq!((app.spaces()[1].name.as_str(), of_rooms(&app, &section)[1].as_str()), ("Kitchen", "Kitchen 14.44 m²"));
    let ifc = String::from_utf8(crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document, "house.ifc").unwrap()).unwrap();
    let said = ifc.lines().find(|l| l.contains("=IFCANNOTATION(") && l.contains(",'Kitchen")).expect("the label is in the file").split('=').next().unwrap().to_string();
    assert!(ifc.lines().any(|l| l.contains("=IFCRELASSIGNSTOPRODUCT(") && l.contains(&format!("({said})"))), "it is assigned to its space");
    // one taken off stays off
    let first = at(&app, "Space 1");
    let _ = app.update(Message::ChangeLabel(section.as_str().into(), first, crate::app::LabelChange::Remove));
    app.tag_plans();
    assert_eq!(of_rooms(&app, &section), ["Kitchen 14.44 m²"]);
}

#[test]
fn a_text_of_a_room_stays_where_it_was_dragged_when_the_room_gets_a_name_another_has_too() {
    let (mut app, plan) = two_rooms();
    let view: Arc<str> = plan.as_str().into();
    let of = |app: &App, k: usize| said(app, &plan)[k].1;
    let (first, second) = (of(&app, 0), of(&app, 2));
    let _ = app.update(Message::MoveNote(view.clone(), 2, [second[0] + 0.5, second[1] + 1.0]));
    app.name_space(0, "Bedroom");
    app.name_space(1, "Bedroom");
    assert_eq!(said(&app, &plan).iter().map(|(t, _)| t.as_str()).step_by(2).collect::<Vec<_>>(), ["Bedroom", "Bedroom"]);
    assert_eq!(of(&app, 0), first, "the other room's stays in place");
    assert_eq!(of(&app, 2), [second[0] + 0.5, second[1] + 1.0]);
    let _ = app.update(Message::MoveNote(view, 0, [first[0] - 0.5, first[1]]));
    assert_eq!(of(&app, 2), [second[0] + 0.5, second[1] + 1.0], "each has a place of its own");
}
