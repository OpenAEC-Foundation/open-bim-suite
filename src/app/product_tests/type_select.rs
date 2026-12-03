//! The type selector at the top of the right pane: the types that fit the selection, re-typing
//! in one step, and a dimension that is the type's (a floor's thickness) that no field and no
//! grip changes.

use crate::app::ext::*;
use crate::app::kinds::modeller::type_follow::TypeRef;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{BuildUpDef, ElementId, PlanarDef, Shape};
use bim_library::Role;
use glam::DVec2;
use openaec_ui::Language;
use suite_modeller::element_props::ElementField;
use suite_modeller::type_select::{type_defined, Current, TypeSelectMessage};
use suite_modeller::*;

fn model() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app
}

/// A floor 4 × 3 m at 3 m, made of build-up `id` (none: loose values, 0.25 m thick).
fn floor(app: &mut App, name: &str, x: f64, id: Option<&str>) -> ElementId {
    let outline = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)].iter().map(|&(a, b)| DVec2::new(a + x, b)).collect();
    let mut p = PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None };
    if let Some(id) = id {
        p = p.with_build_up(BuildUpDef::from_library(&app.library, id));
    }
    app.add_element(name, None, Shape::Planar(p)).unwrap()
}

fn held(app: &App, id: ElementId) -> Option<String> {
    let Shape::Planar(p) = &app.modeller.model.get(id).unwrap().shape else { panic!("planar") };
    p.build_up.as_ref().map(|b| b.id.clone())
}

fn thickness(app: &App, id: ElementId) -> f64 {
    let Shape::Planar(p) = &app.modeller.model.get(id).unwrap().shape else { panic!("planar") };
    p.total_thickness()
}

/// Two build-ups of the floors of the starter library.
fn floor_types(app: &App) -> (String, String) {
    let ids: Vec<String> = app.library.buildups_of(Role::Floor).map(|b| b.id.clone()).collect();
    assert!(ids.len() >= 2, "the starter library has floors");
    (ids[0].clone(), ids[1].clone())
}

#[test]
fn the_selector_lists_the_types_that_fit_and_retypes_in_one_step() {
    let mut app = model();
    let (a, b) = floor_types(&app);
    let id = floor(&mut app, "Floor", 0.0, Some(&a));
    app.keep_model_history();
    app.select_modelled(id);
    let choices = app.type_choices(Language::English).expect("a selector");
    assert!(choices.off.is_none());
    assert!(matches!(&choices.current, Current::Type(c) if c.id.as_deref() == Some(a.as_str())));
    // the build-ups of floors, and no wall's
    let listed: Vec<Option<String>> = choices.options.iter().map(|c| c.id.clone()).collect();
    assert!(listed.contains(&Some(a.clone())) && listed.contains(&Some(b.clone())));
    assert!(app.library.buildups_of(Role::Wall).all(|w| !listed.contains(&Some(w.id.clone()))));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(b.clone()))));
    assert_eq!(held(&app, id).as_deref(), Some(b.as_str()));
    assert_eq!(app.selected_modelled(), vec![id], "same element, still selected");
    let _ = app.update(Message::Undo);
    assert_eq!(held(&app, id).as_deref(), Some(a.as_str()), "one step back");
}

#[test]
fn several_elements_of_a_kind_are_retyped_together_and_mixed_kinds_are_off() {
    let mut app = model();
    let (a, b) = floor_types(&app);
    let (one, two) = (floor(&mut app, "One", 0.0, Some(&a)), floor(&mut app, "Two", 10.0, Some(&a)));
    app.keep_model_history();
    app.select_modelled_all(&[one, two]);
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(b.clone()))));
    assert_eq!((held(&app, one), held(&app, two)), (Some(b.clone()), Some(b.clone())));
    assert_eq!(app.selected_modelled().len(), 2);
    let _ = app.update(Message::Undo);
    assert_eq!((held(&app, one), held(&app, two)), (Some(a.clone()), Some(a)));
    // a floor and a roof are different categories: off, with a reason
    let roof = app.add_element("Roof", None, {
        let Shape::Planar(mut p) = app.modeller.model.get(one).unwrap().shape.clone() else { panic!() };
        if let PlanarForm::Slab { role, .. } = &mut p.form {
            *role = bim_core::SlabRole::Roof;
        }
        Shape::Planar(p)
    }).unwrap();
    app.select_modelled_all(&[one, roof]);
    let choices = app.type_choices(Language::English).unwrap();
    assert!(choices.off.is_some() && choices.options.is_empty(), "{choices:?}");
}

#[test]
fn a_floors_thickness_is_its_types_and_follows_it() {
    let mut app = model();
    let (a, _) = floor_types(&app);
    let (one, two) = (floor(&mut app, "One", 0.0, Some(&a)), floor(&mut app, "Two", 10.0, Some(&a)));
    app.select_modelled(one);
    let e = app.modeller.model.get(one).unwrap();
    assert!(type_defined(e, ElementField::Thickness), "no field for it");
    // typing in it changes nothing
    let before = thickness(&app, one);
    let _ = app.update(Message::ElementField(ElementField::Thickness, "0.9".into()));
    assert_eq!(thickness(&app, one), before);
    // the type's layer made thicker: every floor of that type follows
    let at = app.library.buildups.iter().position(|b| b.id == a).unwrap();
    app.library.buildups[at].layers[0].thickness += 0.1;
    let _ = app.follow_type(TypeRef::BuildUp(&a));
    let want = app.library.buildup(&a).unwrap().layers.iter().map(|l| l.thickness).sum::<f64>();
    assert!((thickness(&app, one) - want).abs() < 1e-9 && (thickness(&app, two) - want).abs() < 1e-9);
}

#[test]
fn loose_values_are_an_own_type_that_can_be_made_a_named_one() {
    let mut app = model();
    let id = floor(&mut app, "Loose", 0.0, None);
    app.keep_model_history();
    app.select_modelled(id);
    let choices = app.type_choices(Language::English).unwrap();
    assert_eq!(choices.current, Current::Own);
    assert!(choices.can_make);
    assert!(type_defined(app.modeller.model.get(id).unwrap(), ElementField::Thickness), "read-only as a type's");
    let types = app.library.buildups.len();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Make));
    let made = held(&app, id).expect("it holds a type now");
    assert!((thickness(&app, id) - 0.25).abs() < 1e-9);
    assert!(app.library.buildup(&made).is_some() && app.library.buildups.len() <= types + 1);
    let _ = app.update(Message::Undo);
    assert_eq!(held(&app, id), None, "one step back");
}

/// The model with a floor plan shown and the second dimension style `Detail` in its document.
fn plan_with_marks() -> (App, String) {
    let mut app = model();
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).expect("a plan of the level");
    app.active_plan = Some(plan.clone().into());
    let mut detail = crate::document::DimensionStyle::standard();
    detail.name = "Detail".into();
    app.document.set_dimension_style(detail);
    assert!(app.document.add_dimension(&plan, [0.0, 0.0], [4.0, 0.0]));
    assert!(app.document.add_note(&plan, [1.0, 1.0], "Remark"));
    (app, plan)
}

fn dimension_style(app: &App, plan: &str) -> usize {
    app.document.view_marks(plan).unwrap().0[0].style
}

#[test]
fn a_picked_dimension_shows_the_same_selector_with_the_dimension_styles() {
    let (mut app, plan) = plan_with_marks();
    assert!(app.type_choices(Language::English).is_none(), "nothing selected, nothing to type");
    app.mark_pick = Some(crate::app::marks::MarkPick::Dimension(0));
    let choices = app.type_choices(Language::English).expect("a selector for a dimension");
    assert!(choices.off.is_none());
    let names: Vec<&str> = choices.options.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Standard", "Detail"]);
    assert!(matches!(&choices.current, Current::Type(c) if c.name == "Standard"));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("Detail".into()))));
    assert_eq!(dimension_style(&app, &plan), 1);
    assert!(matches!(&app.type_choices(Language::English).unwrap().current, Current::Type(c) if c.name == "Detail"));
}

#[test]
fn a_picked_text_has_the_selector_with_the_text_types() {
    let (mut app, _) = plan_with_marks();
    app.mark_pick = Some(crate::app::marks::MarkPick::Note(0));
    let choices = app.type_choices(Language::English).expect("every selection has the selector");
    assert!(choices.off.is_none(), "{choices:?}");
    assert_eq!(choices.options.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Standard"]);
    assert!(matches!(&choices.current, Current::Type(c) if c.name == "Standard"), "a text with the usual values is of the standard type");
}

fn door(app: &mut App, x: f64) -> ElementId {
    let at = glam::DVec3::new(x, 0.0, 0.0);
    app.add_element("Door", None, Shape::Point(bim_core::PointDef { at, rotation: 0.0, size: glam::DVec3::new(0.8, 0.1, 2.0), opening: Some(bim_core::OpeningKind::Door), mirrored: false, role: Default::default() })).unwrap()
}

fn point_size(app: &App, id: ElementId) -> glam::DVec3 {
    let Shape::Point(p) = &app.modeller.model.get(id).unwrap().shape else { panic!("point") };
    p.size
}

#[test]
fn a_door_holds_an_object_type_of_the_library_that_gives_its_size() {
    let mut app = model();
    let id = door(&mut app, 0.0);
    app.keep_model_history();
    app.select_modelled(id);
    let choices = app.type_choices(Language::English).expect("a selector for a door");
    assert!(choices.off.is_none(), "{choices:?}");
    assert_eq!(choices.current, Current::Own, "an element without a type reference holds none");
    let doors: Vec<String> = app.library.object_types_of(bim_library::object::ObjectGroup::Door).map(|o| o.id.clone()).collect();
    assert!(!doors.is_empty());
    let listed: Vec<Option<String>> = choices.options.iter().map(|c| c.id.clone()).collect();
    assert_eq!(listed, doors.iter().map(|d| Some(d.to_string())).collect::<Vec<_>>(), "the types of doors, and no other group's");
    let wide = app.library.object_type(&doors[0]).unwrap().size;
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(doors[0].to_string()))));
    assert_eq!(app.modeller.model.get(id).unwrap().object_type.as_deref(), Some(doors[0].as_str()));
    assert_eq!(point_size(&app, id), glam::DVec3::from_array(wide));
    // its size is the type's now: shown, not typed in
    let e = app.modeller.model.get(id).unwrap();
    assert!(type_defined(e, ElementField::Width) && type_defined(e, ElementField::Depth));
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.get(id).unwrap().object_type, None, "one step back");
    assert_eq!(point_size(&app, id), glam::DVec3::new(0.8, 0.1, 2.0));
}

#[test]
fn a_stair_holds_an_object_type_and_takes_its_width() {
    let mut app = model();
    let path = vec![DVec2::new(0.0, 0.0), DVec2::new(3.6, 0.0)];
    let form = PlanarForm::Stair { base: 0.0, height: 2.8, risers: 16, shape: bim_core::element::StairShape::Run { path, width: 0.8 }, railing: false };
    let id = app.add_element("Stair", None, Shape::Planar(PlanarDef { form, thickness: 0.15, openings: Vec::new(), build_up: None })).unwrap();
    app.select_modelled(id);
    let choices = app.type_choices(Language::English).expect("a selector for a stair");
    let stair = app.library.object_types_of(bim_library::object::ObjectGroup::Stair).next().unwrap().clone();
    assert_eq!(choices.options.len(), app.library.object_types_of(bim_library::object::ObjectGroup::Stair).count());
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(stair.id.clone()))));
    let e = app.modeller.model.get(id).unwrap();
    assert_eq!(e.object_type.as_deref(), Some(stair.id.as_str()));
    let Shape::Planar(PlanarDef { form: PlanarForm::Stair { shape: bim_core::element::StairShape::Run { width, .. }, .. }, .. }) = &e.shape else { panic!("a stair") };
    assert!((width - stair.size[0]).abs() < 1e-9);
}

fn duct(app: &mut App, width: f64, height: f64) -> ElementId {
    let profile = bim_core::ProfileDef::Catalogue { designation: "duct".into(), shape: bim_library::ProfileShape::Rhs { h: height, b: width, t: 0.001, r_out: 0.0, r_in: 0.0 } };
    let shape = Shape::Linear(bim_core::LinearDef { start: glam::DVec3::new(0.0, 0.0, 2.5), end: glam::DVec3::new(4.0, 0.0, 2.5), profile, roll: 0.0, role: bim_core::LinearRole::Duct });
    app.add_element("Duct", None, shape).unwrap()
}

#[test]
fn a_service_run_goes_through_the_same_linear_selector_as_a_beam() {
    let mut app = model();
    let run = duct(&mut app, 0.31, 0.21);
    let beam_shape = Shape::Linear(bim_core::LinearDef { start: glam::DVec3::new(0.0, 2.0, 3.0), end: glam::DVec3::new(4.0, 2.0, 3.0), profile: bim_core::ProfileDef::Rectangle { width: 0.2, height: 0.3 }, roll: 0.0, role: bim_core::LinearRole::Member });
    let beam = app.add_element("Beam", None, beam_shape).unwrap();
    app.keep_model_history();
    app.select_modelled(run);
    let choices = app.type_choices(Language::English).expect("a selector for a duct");
    assert!(choices.off.is_none(), "{choices:?}");
    assert_eq!(choices.current, Current::Own);
    let ducts: Vec<String> = app.library.service_types_of(bim_library::service::Carrier::Duct).filter(|t| t.section == bim_library::service::Section::Rectangular).map(|t| t.id.clone()).collect();
    assert!(!ducts.is_empty() && choices.options.iter().all(|c| c.id.as_ref().is_some_and(|id| ducts.contains(id))));
    // a duct and a beam are different kinds of type: off, with the reason
    app.select_modelled_all(&[run, beam]);
    assert!(app.type_choices(Language::English).unwrap().off.is_some());
    app.select_modelled(run);
    let wanted = ducts[0].clone();
    let series = app.library.service_type(&wanted).unwrap().clone();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(wanted.clone()))));
    let e = app.modeller.model.get(run).unwrap();
    assert_eq!(e.service_type.as_deref(), Some(wanted.as_str()));
    let Shape::Linear(l) = &e.shape else { panic!("linear") };
    let profile = l.profile.profile().unwrap();
    let (lo, hi) = profile.outer().iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let size = hi - lo;
    assert!(series.sizes.iter().any(|s| (s.width - size.x).abs() < 1e-6 && (s.height - size.y).abs() < 1e-6), "a size of the type: {size:?}");
    assert!(matches!(app.type_choices(Language::English).unwrap().current, Current::Type(c) if c.id.as_deref() == Some(wanted.as_str())));
    let _ = app.update(Message::Undo);
    assert_eq!(app.modeller.model.get(run).unwrap().service_type, None);
}

fn lang_of(app: &App) -> bim_library::Lang {
    let _ = app;
    crate::app::kinds::library::explorer_tab::lang(crate::app::generated_language())
}

#[test]
fn duplicating_a_type_copies_it_under_a_new_name_and_retypes_in_one_step() {
    let mut app = model();
    let (a, _) = floor_types(&app);
    let id = floor(&mut app, "Floor", 0.0, Some(&a));
    app.keep_model_history();
    app.select_modelled(id);
    assert!(app.type_choices(Language::English).unwrap().can_duplicate);
    let lang = lang_of(&app);
    let name = app.library.name(&a, lang).unwrap();
    let before = app.library.buildups.len();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    let copy = held(&app, id).expect("it holds a type");
    assert_ne!(copy, a, "the element holds the copy");
    assert_eq!(app.library.buildups.len(), before + 1);
    assert_eq!(app.library.buildup(&copy).unwrap().layers, app.library.buildup(&a).unwrap().layers);
    assert_eq!(app.library.name(&copy, lang), Some(format!("{name} 2")));
    assert!((thickness(&app, id) - app.library.buildup(&a).unwrap().layers.iter().map(|l| l.thickness).sum::<f64>()).abs() < 1e-9);
    // duplicating again: the next free number
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    let second = held(&app, id).unwrap();
    assert_eq!(app.library.name(&second, lang), Some(format!("{name} 2 2")), "a copy of \"{name} 2\"");
    // one step back each
    let _ = app.update(Message::Undo);
    assert_eq!(held(&app, id).as_deref(), Some(copy.as_str()));
    let _ = app.update(Message::Undo);
    assert_eq!(held(&app, id).as_deref(), Some(a.as_str()));
    assert_eq!(app.library.buildups.len(), before);
}

#[test]
fn a_name_that_is_taken_gives_the_next_number() {
    let mut app = model();
    let (a, _) = floor_types(&app);
    let (one, two) = (floor(&mut app, "One", 0.0, Some(&a)), floor(&mut app, "Two", 10.0, Some(&a)));
    app.keep_model_history();
    let lang = lang_of(&app);
    let name = app.library.name(&a, lang).unwrap();
    for id in [one, two] {
        app.select_modelled(id);
        let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(a.clone()))));
        let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    }
    let names: Vec<String> = [one, two].iter().map(|id| app.library.name(&held(&app, *id).unwrap(), lang).unwrap()).collect();
    assert_eq!(names, [format!("{name} 2"), format!("{name} 3")]);
}

#[test]
fn an_object_type_and_a_dimension_style_are_duplicated_the_same_way() {
    let mut app = model();
    let id = door(&mut app, 0.0);
    let door_type = app.library.object_types_of(bim_library::object::ObjectGroup::Door).next().unwrap().id.clone();
    app.select_modelled(id);
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(door_type.clone()))));
    let lang = lang_of(&app);
    let name = app.library.object_type(&door_type).unwrap().name(lang).to_string();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    let copy = app.modeller.model.get(id).unwrap().object_type.clone().unwrap();
    assert_ne!(copy, door_type);
    let made = app.library.object_type(&copy).unwrap();
    assert_eq!(made.name(lang), format!("{name} 2"));
    assert_eq!(made.size, app.library.object_type(&door_type).unwrap().size);
    // a dimension's style
    let (mut app, plan) = plan_with_marks();
    app.mark_pick = Some(crate::app::marks::MarkPick::Dimension(0));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    let names: Vec<&str> = app.document.dimension_styles().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Standard", "Detail", "Standard 2"]);
    assert_eq!(dimension_style(&app, &plan), 2, "the dimension has the copy");
}

#[test]
fn a_type_that_is_not_in_the_library_cannot_be_duplicated_or_edited() {
    let mut app = model();
    let id = floor(&mut app, "Loose", 0.0, None);
    app.select_modelled(id);
    let choices = app.type_choices(Language::English).unwrap();
    assert!(!choices.can_duplicate && !choices.can_edit, "{choices:?}");
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    assert_eq!(held(&app, id), None);
}

#[test]
fn editing_a_type_opens_it_in_the_library_product() {
    use crate::shell::{Msg, Studio};
    let mut studio = Studio::new(App::default());
    studio.set_product(crate::product::Product::Modeller);
    studio.app.new_model("Level 0");
    let (a, _) = floor_types(&studio.app);
    let id = floor(&mut studio.app, "Floor", 0.0, Some(&a));
    studio.app.select_modelled(id);
    assert!(studio.app.type_choices(Language::English).unwrap().can_edit);
    let _ = studio.update(Msg::App(Message::TypeSelect(TypeSelectMessage::Edit)));
    assert_eq!(studio.product(), crate::product::Product::Library);
    assert_eq!(studio.app.buildup_view.picked.as_deref(), Some(a.as_str()), "its editor is open");
}

// ---- the types of the marks of a drawing: texts, lines, sections, grid lines

fn text_of(app: &App, plan: &str) -> crate::document::Note {
    app.document.view_notes(plan).unwrap()[0].clone()
}

fn pick_type(app: &mut App, id: &str) {
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(id.into()))));
}

fn select_note(app: &mut App) {
    app.mark_pick = Some(crate::app::marks::MarkPick::Note(0));
}

#[test]
fn a_text_is_retyped_in_one_step_that_undo_and_redo_take_back_and_put_again() {
    let (mut app, plan) = plan_with_marks();
    app.document.set_text_type(crate::document::TextType { name: "Head".into(), size: 0.005, face: Default::default(), align: crate::document::Align::Center });
    app.keep_model_history();
    select_note(&mut app);
    pick_type(&mut app, "Head");
    let note = text_of(&app, &plan);
    assert_eq!((note.size, note.align, note.ty.as_deref()), (0.005, crate::document::Align::Center, Some("Head")));
    assert!(matches!(&app.type_choices(Language::English).unwrap().current, Current::Type(c) if c.name == "Head"));
    let _ = app.update(Message::Undo);
    let note = text_of(&app, &plan);
    assert_eq!((note.size, note.ty.clone()), (crate::document::NOTE_HEIGHT, None), "one step back");
    let _ = app.update(Message::Redo);
    assert_eq!(text_of(&app, &plan).size, 0.005, "and put again");
}

#[test]
fn a_text_with_values_of_no_type_is_own_and_make_type_names_them_in_one_step() {
    let (mut app, plan) = plan_with_marks();
    // values no type has: as a file from before the types could have them
    let mut notes = app.document.annotations();
    notes.views.iter_mut().find(|v| v.path == plan).unwrap().notes[0].size = 0.004;
    app.document.set_annotations(&notes);
    app.keep_model_history();
    select_note(&mut app);
    let choices = app.type_choices(Language::English).unwrap();
    assert!(matches!(choices.current, Current::Own) && choices.can_make, "{choices:?}");
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Make));
    let note = text_of(&app, &plan);
    assert_eq!((note.size, note.ty.as_deref()), (0.004, Some("Own 1")));
    assert_eq!(app.document.text_types().len(), 2);
    let _ = app.update(Message::Undo);
    assert_eq!((app.document.text_types().len(), text_of(&app, &plan).ty), (1, None), "the type and the text are taken back together");
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.text_types().len(), 2);
}

#[test]
fn a_texts_type_is_duplicated_edited_renamed_and_deleted_each_in_one_undoable_step() {
    let (mut app, plan) = plan_with_marks();
    app.keep_model_history();
    select_note(&mut app);
    // duplicated: the text holds the copy
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    assert_eq!(text_of(&app, &plan).ty.as_deref(), Some("Standard 2"));
    let _ = app.update(Message::Undo);
    assert_eq!((app.document.text_types().len(), text_of(&app, &plan).ty), (1, None));
    let _ = app.update(Message::Redo);
    assert_eq!(text_of(&app, &plan).ty.as_deref(), Some("Standard 2"));
    // its values typed over: the text follows
    let fields = app.type_choices(Language::English).unwrap().fields;
    assert!(fields.iter().any(|f| f.key == "size" && f.editable), "{fields:?}");
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Field("size".into(), "5".into())));
    assert_eq!(text_of(&app, &plan).size, 0.005);
    let _ = app.update(Message::Undo);
    assert_eq!(text_of(&app, &plan).size, crate::document::NOTE_HEIGHT);
    let _ = app.update(Message::Redo);
    assert_eq!(text_of(&app, &plan).size, 0.005);
    // a value that is no length is refused and leaves everything as it was
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Field("size".into(), "wide".into())));
    assert_eq!(text_of(&app, &plan).size, 0.005);
    // renamed
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Field("name".into(), "Title".into())));
    assert_eq!(text_of(&app, &plan).ty.as_deref(), Some("Title"));
    let _ = app.update(Message::Undo);
    assert_eq!(text_of(&app, &plan).ty.as_deref(), Some("Standard 2"));
    let _ = app.update(Message::Redo);
    // deleted: the text keeps its values, as an own type
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Delete));
    assert_eq!((app.document.text_types().len(), text_of(&app, &plan).size), (1, 0.005));
    assert!(matches!(app.type_choices(Language::English).unwrap().current, Current::Own));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.text_types().len(), 2);
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.text_types().len(), 1);
}

#[test]
fn the_standard_type_cannot_be_renamed_or_deleted() {
    let (mut app, _) = plan_with_marks();
    select_note(&mut app);
    let choices = app.type_choices(Language::English).unwrap();
    assert!(!choices.can_delete);
    assert!(choices.fields.iter().any(|f| f.key == "name" && !f.editable));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Delete));
    assert_eq!(app.document.text_types().len(), 1);
}

#[test]
fn a_dimension_style_duplicate_is_one_undoable_step() {
    let (mut app, plan) = plan_with_marks();
    app.keep_model_history();
    app.mark_pick = Some(crate::app::marks::MarkPick::Dimension(0));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    assert_eq!(dimension_style(&app, &plan), 2);
    let _ = app.update(Message::Undo);
    assert_eq!((app.document.dimension_styles().len(), dimension_style(&app, &plan)), (2, 0), "the copy and the dimension holding it are taken back together");
    let _ = app.update(Message::Redo);
    assert_eq!((app.document.dimension_styles().len(), dimension_style(&app, &plan)), (3, 2));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("Detail".into()))));
    assert_eq!(dimension_style(&app, &plan), 1);
    let _ = app.update(Message::Undo);
    assert_eq!(dimension_style(&app, &plan), 2);
}

#[test]
fn a_drawn_line_holds_a_line_type_that_is_retyped_and_taken_back() {
    let (mut app, plan) = plan_with_marks();
    app.document.add_view_lines(&plan, &[[[0.0, 0.0], [1.0, 0.0]]]);
    app.document.set_line_type_values(crate::document::LineType { name: "Hidden".into(), style: None });
    app.keep_model_history();
    app.mark_pick = Some(crate::app::marks::MarkPick::Line(0));
    let choices = app.type_choices(Language::English).unwrap();
    assert!(choices.off.is_none() && matches!(&choices.current, Current::Type(c) if c.name == "Standard"), "{choices:?}");
    pick_type(&mut app, "Hidden");
    assert_eq!(app.document.line_type_of(&plan, 0).map(|t| t.name.as_str()), Some("Hidden"));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.line_type_of(&plan, 0).map(|t| t.name.as_str()), Some("Standard"));
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.line_type_of(&plan, 0).map(|t| t.name.as_str()), Some("Hidden"));
}

#[test]
fn a_section_mark_is_typed_by_its_kind_depth_and_scale() {
    let (mut app, _) = plan_with_marks();
    let section = app.document.add_section("A", [0.0, 0.0], [4.0, 0.0], 7.5).unwrap();
    app.document.set_section_type_values(crate::document::SectionType { name: "Detail".into(), kind: crate::document::SectionKind::Section, depth: 3.0, scale: 20.0 });
    app.keep_model_history();
    app.mark_pick = Some(crate::app::marks::MarkPick::Section(0));
    let choices = app.type_choices(Language::English).unwrap();
    assert!(matches!(choices.current, Current::Own) && choices.can_make, "a depth of its own matches no type: {choices:?}");
    pick_type(&mut app, "Detail");
    let s = app.document.section(&section).unwrap();
    assert_eq!((s.depth, s.scale), (3.0, 20.0));
    let _ = app.update(Message::Undo);
    let s = app.document.section(&section).unwrap();
    assert_eq!((s.depth, s.ty.clone()), (7.5, None));
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.section(&section).unwrap().depth, 3.0);
}

#[test]
fn a_grid_line_holds_a_grid_type() {
    let mut app = model();
    app.modeller_insert_grid_for_test();
    app.document.set_grid_type_values(crate::document::GridType { name: "Large".into(), bubble: 6.0, extension: 2.0 });
    app.keep_model_history();
    app.picked_grid = Some(0);
    let name = app.modeller.model.grids()[0].name.clone();
    let choices = app.type_choices(Language::English).unwrap();
    assert!(choices.off.is_none() && matches!(&choices.current, Current::Type(c) if c.name == "Standard"), "{choices:?}");
    pick_type(&mut app, "Large");
    assert_eq!(app.document.grid_type_of(&name).bubble, 6.0);
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.grid_type_of(&name).bubble, 4.0);
    let _ = app.update(Message::Redo);
    assert_eq!(app.document.grid_type_of(&name).bubble, 6.0);
}

// ---- the link of a project type to the general library

const GENERAL: &str = bim_library::link::GENERAL;

/// A model with a door of the first door type of the library, the type linked to the general
/// library as it stood before the general library changed its size: the project holds the old
/// version, the general library has the new one. Gives the door and the type's id.
fn door_with_a_stale_link() -> (App, ElementId, String) {
    let mut app = model();
    let general = bim_library::link::source(GENERAL).unwrap();
    let ty = app.library.object_types_of(bim_library::object::ObjectGroup::Door).next().unwrap().id.clone();
    let id = door(&mut app, 0.0);
    // the project's version is the old one
    let at = app.library.object_types.iter().position(|o| o.id == ty).unwrap();
    app.library.object_types[at].size[0] += 0.1;
    assert!(app.library.link_taken(GENERAL, general, &ty, &ty));
    // (the link remembers the state of the old version: the general library has changed since)
    let old = app.library.fingerprint(bim_library::link::LinkKind::Object, &ty).unwrap();
    app.library.links[0].state = old;
    app.select_modelled(id);
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(ty.clone()))));
    app.keep_model_history();
    (app, id, ty)
}

#[test]
fn a_linked_type_follows_the_general_library_with_its_elements_in_one_undoable_step() {
    let (mut app, id, ty) = door_with_a_stale_link();
    let general_size = glam::DVec3::from_array(bim_link_source().object_type(&ty).unwrap().size);
    assert_ne!(point_size(&app, id), general_size, "the door has the old version");
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::RefreshLinks));
    assert_eq!(app.library.object_type(&ty).unwrap().size, bim_link_source().object_type(&ty).unwrap().size);
    assert_eq!(point_size(&app, id), general_size, "the door follows its type");
    assert!(app.library.in_sync(&ty));
    let _ = app.update(Message::Undo);
    assert_ne!(point_size(&app, id), general_size, "one step takes back the type and the door");
    assert_ne!(app.library.object_type(&ty).unwrap().size, bim_link_source().object_type(&ty).unwrap().size);
    let _ = app.update(Message::Redo);
    assert_eq!(point_size(&app, id), general_size);
}

fn bim_link_source() -> &'static bim_library::Library {
    bim_library::link::source(GENERAL).unwrap()
}

#[test]
fn a_linked_type_is_not_edited_here_until_its_link_is_broken() {
    let (mut app, _, ty) = door_with_a_stale_link();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::RefreshLinks));
    let size = app.library.object_type(&ty).unwrap().size;
    // an edit of the linked type is taken back at once, and the status says why
    app.library.object_types.iter_mut().find(|o| o.id == ty).unwrap().size[0] += 1.0;
    app.keep_model_history();
    assert_eq!(app.library.object_type(&ty).unwrap().size, size);
    assert!(matches!(&app.status, crate::app::Status::Error(why) if why.contains("linked")), "{:?}", app.status);
    // broken, it is the project's own and is edited freely
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::BreakLink(ty.clone())));
    assert!(!app.library.in_sync(&ty) && app.library.link_of(&ty).is_some_and(|l| l.broken));
    app.library.object_types.iter_mut().find(|o| o.id == ty).unwrap().size[0] += 1.0;
    app.keep_model_history();
    assert_eq!(app.library.object_type(&ty).unwrap().size[0], size[0] + 1.0);
    // and no change of the general library reaches it
    app.library.links[0].state = "stale".into();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::RefreshLinks));
    assert_eq!(app.library.object_type(&ty).unwrap().size[0], size[0] + 1.0);
}

#[test]
fn breaking_and_restoring_a_link_are_each_one_undoable_step_and_the_elements_follow_the_restore() {
    let (mut app, id, ty) = door_with_a_stale_link();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::RefreshLinks));
    let general_size = glam::DVec3::from_array(bim_link_source().object_type(&ty).unwrap().size);
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::BreakLink(ty.clone())));
    assert!(app.library.link_of(&ty).unwrap().broken);
    let _ = app.update(Message::Undo);
    assert!(!app.library.link_of(&ty).unwrap().broken, "the break is one step");
    let _ = app.update(Message::Redo);
    // the project's own version, then the general library's again
    let at = app.library.object_types.iter().position(|o| o.id == ty).unwrap();
    app.library.object_types[at].size[0] += 0.5;
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::RefreshLinks));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(ty.clone()))));
    let own = app.library.object_type(&ty).unwrap().size;
    assert_ne!(glam::DVec3::from_array(own), general_size);
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::RestoreLink(ty.clone())));
    assert!(app.library.in_sync(&ty));
    assert_eq!(point_size(&app, id), general_size, "the door follows the restored type");
    let _ = app.update(Message::Undo);
    assert!(app.library.link_of(&ty).unwrap().broken);
    assert_eq!(app.library.object_type(&ty).unwrap().size, own);
    let _ = app.update(Message::Redo);
    assert_eq!(point_size(&app, id), general_size);
}

#[test]
fn the_selector_says_whether_a_type_is_linked_or_the_projects_own() {
    let (mut app, id, ty) = door_with_a_stale_link();
    app.select_modelled(id);
    let choices = app.type_choices(Language::English).unwrap();
    assert_eq!(choices.held.as_deref(), Some(ty.as_str()));
    // (the words are in the pane; the state they say is in the library)
    assert!(app.library.link_of(&ty).is_some_and(|l| !l.broken));
    // a project from before the links has none: its type is the project's own, and can be linked
    // when the general library has one just as it
    let mut old = model();
    let door_type = old.library.object_types_of(bim_library::object::ObjectGroup::Door).next().unwrap().id.clone();
    assert!(old.library.links.is_empty() && old.library.link_of(&door_type).is_none());
    let _ = old.update(Message::TypeSelect(TypeSelectMessage::RefreshLinks));
    assert!(old.library.links.is_empty(), "nothing to follow");
    let _ = old.update(Message::TypeSelect(TypeSelectMessage::LinkIdentical(door_type.clone())));
    assert!(old.library.in_sync(&door_type));
    let _ = old.update(Message::Undo);
    assert!(old.library.link_of(&door_type).is_none(), "linking is one step too");
}

#[test]
fn an_object_type_edited_follows_to_its_elements_and_a_door_takes_the_sill_of_its_type() {
    let mut app = model();
    let id = door(&mut app, 0.0);
    app.keep_model_history();
    let doors: Vec<String> = app.library.object_types_of(bim_library::object::ObjectGroup::Door).map(|o| o.id.clone()).collect();
    app.select_modelled(id);
    // a type that mounts its door 0.2 m above the floor
    let at = app.library.object_types.iter().position(|o| o.id == doors[0]).unwrap();
    app.library.object_types[at].base = 0.2;
    app.keep_model_history();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(doors[0].clone()))));
    let foot = |app: &App| match &app.modeller.model.get(id).unwrap().shape {
        Shape::Point(p) => p.at.z,
        _ => panic!("point"),
    };
    assert!((foot(&app) - 0.2).abs() < 1e-9, "the sill is the type's");
    // the type's size changes: the door follows
    app.library.object_types[at].size[0] = 1.1;
    let followed = app.follow_type(TypeRef::Object(&doors[0]));
    assert_eq!(followed.changed, vec![id]);
    assert_eq!(point_size(&app, id).x, 1.1);
    assert_eq!(app.type_use(TypeRef::Object(&doors[0])).stale, Vec::<ElementId>::new());
}
