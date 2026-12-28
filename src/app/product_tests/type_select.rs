//! The type selector at the top of the right pane: the types that fit the selection, re-typing
//! in one step, and a dimension that is the type's (a floor's thickness) that no field and no
//! grip changes.

use crate::app::kinds::modeller::type_follow::TypeRef;
use crate::app::{App, Message};
use bim_core::element::PlanarForm;
use bim_core::{BuildUpDef, ElementId, PlanarDef, Shape};
use bim_library::Role;
use glam::DVec2;
use openaec_ui::Language;
use suite_modeller::element_props::ElementField;
use suite_modeller::type_select::{type_defined, Current, TypeSelectMessage};
use suite_library::ObjectsExt;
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
    let form = PlanarForm::Stair { base: 0.0, height: 2.8, risers: 16, shape: bim_core::element::StairShape::Run { path, width: 0.8, winders: 0 }, railing: false };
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
    let ducts: Vec<String> = app.library.service_types_of(bim_library::service::Carrier::Duct).map(|t| t.id.clone()).collect();
    assert!(!ducts.is_empty() && choices.options.iter().all(|c| c.id.as_ref().is_some_and(|id| ducts.contains(id))));
    // a duct and a beam are different kinds of type: off, with the reason
    app.select_modelled_all(&[run, beam]);
    assert!(app.type_choices(Language::English).unwrap().off.is_some());
    app.select_modelled(run);
    assert!(choices.options.iter().any(|c| c.id.as_deref()==Some("duct.spiral-galvanised")));
    let wanted = "duct.rectangular-galvanised".to_string();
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

#[test]
fn editing_the_profile_of_a_steel_beam_makes_its_type_and_opens_the_profile_editor() {
    use crate::shell::{Msg, Studio};
    let mut studio = Studio::new(App::default());
    studio.set_product(crate::product::Product::Modeller);
    studio.app.new_model("Level 0");
    let beam = bim_core::LinearDef { start: glam::DVec3::ZERO, end: glam::DVec3::new(4.0, 0.0, 0.0), profile: bim_core::ProfileDef::steel("HEA 220").unwrap(), roll: 0.0, role: Default::default() };
    let id = studio.app.add_element("Beam", None, bim_core::Shape::Linear(beam)).unwrap();
    studio.app.select_modelled(id);
    assert!(studio.app.type_choices(Language::English).unwrap().can_edit);
    let _ = studio.update(Msg::App(Message::TypeSelect(TypeSelectMessage::Edit)));
    assert_eq!(studio.product(), crate::product::Product::Library);
    let picked = studio.app.profile_view.picked.clone().expect("its type in the editor");
    assert_eq!(studio.app.library.linear_name(&picked, bim_library::Lang::En).as_deref(), Some("HEA 220"));
    // the beam follows the profile, also as a shape of its own
    let _ = studio.update(Msg::App(Message::Profile(crate::app::kinds::library::profiles::ProfileMessage::Free)));
    let bim_core::Shape::Linear(l) = &studio.app.modeller.model.get(id).unwrap().shape else { panic!() };
    assert!(matches!(&l.profile, bim_core::ProfileDef::Catalogue { shape: bim_library::ProfileShape::Polygon { outer, .. }, .. } if outer.len() == 12), "{:?}", l.profile);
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

#[test]
fn the_title_of_a_view_on_a_sheet_holds_a_type() {
    let mut app = model();
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan(&level).unwrap();
    let sheet = app.document.add_sheet("Sheet");
    app.document.place_plan(&sheet, &plan).unwrap();
    let _ = app.update(Message::OpenDocSheet(std::sync::Arc::from(sheet.as_str())));
    let _ = app.update(Message::PickOnSheet(Some(suite_app::app::drawings::paper::SheetPick::Title(0))));
    let choices = app.type_choices(Language::English).unwrap();
    assert!(choices.off.is_none() && matches!(&choices.current, Current::Type(c) if c.name == "Standard"), "{choices:?}");
    assert_eq!(choices.options.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Standard", "With line", "Name only"]);
    let held = |app: &App| { let v = &app.document.sheet(&sheet).unwrap().views[0]; app.document.view_title_type_of(v).clone() };
    pick_type(&mut app, "With line");
    assert!(held(&app).line > 0.0);
    let _ = app.update(Message::Undo);
    assert_eq!(held(&app).name, "Standard");
    let _ = app.update(Message::Redo);
    assert_eq!(held(&app).name, "With line");
    // picked by its view, the type can be given there too
    let _ = app.update(Message::SetTitleType(std::sync::Arc::from(sheet.as_str()), 0, "Name only".into()));
    assert_eq!(held(&app).scale_size, 0.0);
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
    // the object's pane in the Library says so, and its button makes the door as the type is now
    app.object_update(crate::app::objects::ObjectMessage::Pick(doors[0].clone()));
    let used = app.type_use(TypeRef::Object(&doors[0]));
    assert_eq!((used.elements, used.stale), (vec![id], vec![id]));
    app.object_update(crate::app::objects::ObjectMessage::Follow);
    assert_eq!(point_size(&app, id).x, 1.1);
    assert_eq!(app.type_use(TypeRef::Object(&doors[0])).stale, Vec::<ElementId>::new());
}

#[test]
fn imported_floors_share_named_types_and_only_a_change_takes_one_over() {
    let mut app = App::default();
    let mut layers = Vec::new();
    for (id, mm) in [(31, 250), (32, 200), (33, 200)] {
        let x = (id-31) as f32 * 6.;
        let mut layer = take_over::boxed(id, [x, 0., -2.6 - mm as f32 / 1000.], [x + 5., 4., -2.6]);
        layer.name = "Floors".into();
        layer.props = vec![(id, serde_json::json!({"Class":"IfcSlab","category":"Floors","family":"Floor",
            "type":format!("Concrete_{mm}"),"materials":"C20/25"}).to_string())];
        layers.push(layer);
    }
    let file = std::sync::Arc::new(crate::model::Model::new("floors.ifcx".into(), "IFCX", layers));
    app.modeller.in_modeller = true;
    app.set_model(file.clone());
    app.set_model(file);
    app.click(Some(crate::selection::Pickable::Element(31)), false);
    let shown = app.type_choices(Language::English).unwrap();
    assert_eq!(shown.category, "Floor");
    assert!(matches!(&shown.current, Current::Type(c) if c.name == "Concrete_250"));
    assert!(shown.off.is_none() && shown.can_duplicate);
    assert_eq!(shown.options.iter().filter(|c| c.name.starts_with("Concrete_")).count(), 2);
    let other = shown.options.iter().find(|c| c.name == "Concrete_200").unwrap().id.clone().unwrap();
    app.retype_selection(shown.held.as_ref().unwrap());
    assert!(app.modeller.taken.is_empty());
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(other.clone()))));
    let id = app.selected_modelled()[0];
    assert_eq!(held(&app, id), Some(other));
    assert_eq!(thickness(&app, id), 0.2);
    let Shape::Planar(p) = &app.modeller.model.get(id).unwrap().shape else {panic!()};
    assert!(matches!(&p.form, PlanarForm::Slab {outline, top, ..} if *top == -2.6 && outline.len() == 4));
    assert_eq!(app.modeller.taken.len(), 1);
    let _ = app.update(Message::Undo);
    assert!(app.modeller.taken.is_empty());
    app.click(Some(crate::selection::Pickable::Element(31)), false);
    assert_eq!(app.type_choices(Language::English).unwrap().current, shown.current);
}

fn typed_file() -> crate::model::Model {
    let mut layers = Vec::new();
    for (id,category,name,lo,hi) in [
        (10,"Structural framing","Wide",[0.,-0.18,-0.2],[4.,0.18,0.2]),
        (11,"Structural framing","Small",[3.9,0.,-0.11],[4.1,3.,0.11]),
        (12,"Structural columns","Square",[5.,5.,0.],[5.3,5.3,4.]),
        (13,"Structural foundations","Pile A",[6.,6.,-8.],[6.25,6.25,0.]),
        (14,"Structural foundations","Pile B",[7.,7.,-9.],[7.35,7.35,0.]),
    ] {
        let mut layer = take_over::boxed(id,lo,hi);
        layer.name = category.into();
        layer.props = vec![(id,serde_json::json!({"category":category,"type":name,"SourceTypeId":format!("s{id}")}).to_string())];
        layers.push(layer);
    }
    crate::model::Model::new("types.ifcx".into(),"IFCX",layers)
}

fn open_typed(file: crate::model::Model) -> App {
    let mut app = App::default();
    app.modeller.in_modeller = true;
    app.annotates = true;
    app.set_model(std::sync::Arc::new(file));
    app
}

fn imported_beam(app: &App, local: u64) -> ElementId {
    app.modeller.model.iter().find(|e| e.source.as_ref().is_some_and(|s| s["localId"]==local.to_string())).unwrap().id
}

fn pick_file(app: &mut App, id: u64) {
    let scene = app.model.as_ref().unwrap();
    let shown = scene.element_with_key(crate::model::ElementKey { model: 0, source: id }).unwrap();
    app.click(Some(crate::selection::Pickable::Element(shown)), false);
}

#[test]
fn source_members_survive_conversion_with_roles_profile_and_axis() {
    use crate::loaders::{Source,Progress};
    let mut file=typed_file();
    file.project.levels=vec![("Ground".into(),0.),("Other".into(),0.),("Ground".into(),0.)];
    assert_eq!(crate::document::Document::from_model(&file).levels().len(),2);
    let mut bytes=Vec::new();
    crate::export::ifcx::write(&file,&crate::document::Document::from_model(&file),"types.ifcx",&mut bytes).unwrap();
    let doc:serde_json::Value=serde_json::from_slice(&bytes).unwrap();
    let attrs:Vec<_>=doc["data"].as_array().unwrap().iter().map(|n|&n["attributes"]).filter(|a|a.get("openaec::linearSweep").is_some()).collect();
    assert_eq!(attrs.len(),5);
    assert!(attrs.iter().all(|a|a["openaec::sourceType"]["key"].is_string()));
    let file=crate::loaders::load_with(&Source::Bytes{name:"types.ifcx".into(),data:std::sync::Arc::new(bytes)},&Progress::default()).unwrap();
    assert_eq!(file.layers.iter().map(|l| l.elements.len()).sum::<usize>(),5);
    let mut app=open_typed(file);
    for (name,category) in [("Small","Beam"),("Wide","Beam"),("Square","Column"),("Pile A","Pile")] {
        if category == "Beam" {
            let beam = app.modeller.model.iter().find(|e| e.source.as_ref().is_some_and(|s|s["type"]==name)).unwrap().id;
            app.select_modelled(beam);
        } else {
            let id=app.models[0].model.elements_with("type",name)[0];
            pick_file(&mut app,id);
        }
        let c=app.type_choices(Language::English).unwrap();
        assert_eq!(c.category,category);
        assert!(matches!(c.current,Current::Type(ref v) if v.name==name));
        assert!(c.held.is_some(),"{name}");
    }
    assert!(app.modeller.taken.is_empty());
    let c=app.type_choices(Language::English).unwrap();
    assert!(!c.options.iter().any(|o|o.name=="Square"));
    let other=c.options.iter().find(|o|o.name=="Pile B").unwrap().id.clone().unwrap();
    app.retype_selection(&other);
    let e=app.defined().unwrap();
    assert_eq!(e.linear_kind(),Some(bim_core::LinearKind::Pile));
    assert_eq!(app.type_choices(Language::English).unwrap().held,Some(other));
}

#[test]
fn edit_a_sweep_then_change_length_and_join_as_native_members() {
    let mut app=open_typed(typed_file());
    app.select_modelled(imported_beam(&app,10));
    let _=app.update(Message::EditMode);
    assert!(app.modeller.edit.as_ref().is_some_and(|e|e.mesh.is_none()));
    let a=app.defined().unwrap().id;
    let _=app.update(Message::EditMode);
    app.select_modelled(imported_beam(&app,11));
    let wide=app.type_choices(Language::English).unwrap().options.iter().find(|o|o.name=="Wide").unwrap().id.clone();
    let _=app.update(Message::TypeSelect(TypeSelectMessage::Pick(wide)));
    assert_eq!(app.modeller.model.connections_of(a).count(),1);
    let length=|app:&App| {
        let Shape::Linear(axis)=&app.modeller.model.get(a).unwrap().shape else {panic!()};
        axis.end.distance(axis.start)
    };
    app.select_modelled(a);
    let _=app.update(Message::ElementField(ElementField::AxisLength,"5,25".into()));
    assert_eq!(length(&app),4.);
    let _=app.update(Message::ElementFieldDone);
    assert_eq!(length(&app),5.25);
    let _=app.update(Message::Undo);
    assert_eq!(length(&app),4.);
    assert_eq!(app.modeller.model.connections_of(a).count(),1);
}

#[test]
fn a_family_swap_keeps_instance_placement_and_undo_restores_the_original() {
    let mut a=take_over::boxed(40,[5.,2.,0.],[6.,3.,1.]);
    let b=take_over::boxed(41,[0.,0.,0.],[2.,1.,1.]);
    let n=a.positions.len() as u32/3;
    a.positions.extend(b.positions);
    a.normals.extend(b.normals);
    a.elements.push((41,a.indices.len() as u32,b.indices.len() as u32));
    a.indices.extend(b.indices.into_iter().map(|i|i+n));
    a.name="Furniture".into();
    a.props.clear();
    for (id,name,origin,axes) in [(40,"A",[6,2,0],[0,1,0,-1,0,0,0,0,1]),(41,"B",[0,0,0],[1,0,0,0,1,0,0,0,1])] {
        let frame=serde_json::json!([origin,axes]).to_string();
        a.props.push((id,serde_json::json!({"category":"Furniture","family":"Desk","type":name,"SourceTypeId":name,"SourceFrame":frame,"id":id}).to_string()));
    }
    let mut app=open_typed(crate::model::Model::new("objects.ifcx".into(),"IFCX",vec![a]));
    pick_file(&mut app,40);
    let c=app.type_choices(Language::English).unwrap();
    let other=c.options.iter().find(|o|o.name=="B").unwrap().id.clone();
    let _=app.update(Message::TypeSelect(TypeSelectMessage::Pick(other)));
    let height=|app:&App| {
        let bounds=app.models[0].model.element_bounds(40).unwrap();
        bounds.max[1]-bounds.min[1]
    };
    assert_eq!(height(&app),2.);
    assert_eq!(app.models[0].model.elements_with("type","B").len(),2);
    let _=app.update(Message::Undo);
    assert_eq!(height(&app),1.);
    assert_eq!(app.models[0].model.elements_with("type","A"),vec![40]);
}

#[test]
fn a_converted_wall_keeps_its_opening_across_a_type_change() {
    use crate::loaders::{Source,Progress};
    let file=take_over::house();
    let mut bytes=Vec::new();
    crate::export::ifcx::write(&file,&crate::document::Document::from_model(&file),"walls.ifcx",&mut bytes).unwrap();
    let file=crate::loaders::load_with(&Source::Bytes{name:"walls.ifcx".into(),data:std::sync::Arc::new(bytes)},&Progress::default()).unwrap();
    let id=*file.project.walls.keys().next().unwrap();
    let mut app=open_typed(file);
    pick_file(&mut app,id);
    let shown=app.type_choices(Language::English).unwrap();
    assert_eq!(shown.category,"Wall");
    let other=shown.options.iter().find(|t|t.id!=shown.held).unwrap().id.as_ref().unwrap();
    app.retype_selection(other);
    let Shape::Planar(wall)=&app.defined().unwrap().shape else {panic!()};
    assert_eq!(wall.openings.len(),1);
    assert_eq!(wall.build_up.as_ref().unwrap().id,*other);
}

#[test]
fn a_cut_member_is_never_replaced_by_its_bounding_box() {
    let mut file=typed_file();
    file.layers[0].positions[2]+=0.12;
    let mut app=open_typed(file);
    app.select_modelled(imported_beam(&app,10));
    let _=app.update(Message::EditMode);
    let e=app.defined().unwrap();
    let form=e.fitted.as_ref().expect("retain the cut");
    let volume=form.solid(&e.shape).unwrap().volume();
    assert!(volume < 4.*0.36*0.4);
    assert!(!app.type_choices(Language::English).unwrap().options.iter().any(|o|o.name=="HEA 100"));
}

#[test]
fn explorer_lists_source_types_and_follows_adoption_and_undo() {
    use suite_modeller::explorer::ExplorerMessage;
    let file = typed_file();
    let mut other = take_over::boxed(16, [0.,4.,0.], [0.3,4.3,4.]);
    other.props = vec![(16, file.props[&12].clone())];
    let mut layers: Vec<_> = file.layers.iter().cloned().collect();
    for layer in &mut layers {
        layer.props = layer.elements.iter().map(|(id, _, _)| (*id, file.props[id].clone())).collect();
    }
    layers.push(other);
    let mut app = open_typed(crate::model::Model::new("types.ifcx".into(), "IFCX", layers));
    let rows = |app: &App| app.explorer_rows(Language::English);
    app.explorer_message(ExplorerMessage::Toggle("types".into()));
    assert_eq!(rows(&app).iter().find(|r| r.key == "types").unwrap().count, Some(5));
    let wide = rows(&app).into_iter().find(|r| r.label == "Square").unwrap();
    assert_eq!(wide.count, Some(2));
    app.explorer_message(wide.on_click);
    assert_eq!(app.sel.items().len(), 2);
    assert!(matches!(app.type_choices(Language::English).unwrap().current, Current::Type(c) if c.name=="Square"));
    app.explorer_message(ExplorerMessage::Toggle(wide.key));
    let one = rows(&app).into_iter().find(|r| r.label == "#12").unwrap();
    app.explorer_message(one.on_click);
    assert_eq!(app.sel.items().len(), 1);
    let other = app.type_choices(Language::English).unwrap().options.into_iter().find(|o| o.name != "Square" && o.id.is_some()).unwrap();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(other.id)));
    assert_eq!(rows(&app).iter().find(|r| r.label == "Square").unwrap().count, Some(1));
    let _ = app.update(Message::Undo);
    assert_eq!(rows(&app).iter().find(|r| r.label == "Square").unwrap().count, Some(2));
}

#[test]
fn opening_a_frame_connects_both_beams_and_their_faces_follow_changes() {
    use suite_modeller::transform::Map;
    use crate::loaders::{Source,Progress};
    let mut file = typed_file();
    // The branch ends on the physical face of a narrower through member.
    let mut main = take_over::boxed(20, [0., -0.18, -0.2], [6., 0.18, 0.2]);
    main.props = vec![(20,file.props[&10].clone())];
    let mut end = take_over::boxed(21, [3.9, 0.18, -0.11], [4.1, 3., 0.11]);
    end.props = vec![(21,file.props[&11].clone())];
    file = crate::model::Model::new("face.ifcx".into(), "IFCX",vec![main,end]);
    file.project.components.push(std::sync::Arc::new(serde_json::json!({"key":"abc","version":1,"elements":{"20":{"parameters":[{"id":7,"value":{"integer":8}}]}}})));
    let mut app = open_typed(file);
    let (a,b) = (imported_beam(&app,20), imported_beam(&app,21));
    let axis = |app: &App, id| {
        let Shape::Linear(l) = app.modeller.model.get(id).unwrap().shape_in_project(&app.modeller.model.grid) else { panic!() };
        l
    };
    assert_eq!(app.modeller.model.connections_of(a).count(),1);
    assert!(!app.unsaved());
    assert_eq!(app.model.as_ref().unwrap().props.len(),2);
    app.select_modelled(a);
    let small = app.type_choices(Language::English).unwrap().options.into_iter().find(|o|o.name=="Small").unwrap();
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(small.id)));
    assert!((axis(&app,b).start.y-0.1).abs()<1e-6);
    assert_eq!(app.modeller.model.connections_of(a).count(),1);
    let moved = app.transform_elements(&[a],&Map::Shift(glam::DVec3::Y*0.25),false);
    assert_eq!(moved,vec![a]);
    assert!((axis(&app,b).start.y-0.35).abs()<1e-6);
    assert!((axis(&app,b).end.y-3.).abs()<1e-6);
    let mut bytes=Vec::new();
    crate::export::ifcx::write(app.model.as_ref().unwrap(),&app.document_now(),"again.ifcx",&mut bytes).unwrap();
    let back = crate::loaders::load_with(&Source::Bytes{name:"again.ifcx".into(),data:std::sync::Arc::new(bytes)},&Progress::default()).unwrap();
    let again = open_typed(back);
    assert_eq!(again.modeller.model.connections_of(a).count(),1);
    assert_eq!(axis(&again,b),axis(&app,b));
    assert_eq!(again.model.as_ref().unwrap().project.components[0]["elements"]["20"]["parameters"][0]["value"]["integer"],8);
    assert_eq!(again.model.as_ref().unwrap().props.len(),2);
}

#[test]
fn copying_a_reference_column_uses_two_clicks_and_leaves_the_original() {
    use crate::app::ext::*;
    use suite_modeller::transform::TransformKind;
    let mut app = open_typed(typed_file());
    pick_file(&mut app,12);
    let initial = app.modeller.model.iter().count();
    let (w,h) = (1000.,800.);
    let (z, ..) = app.work_plane();
    let (x,y) = app.on_screen(glam::DVec3::new(1.,1.,z),w,h).unwrap();
    let (u,v) = app.on_screen(glam::DVec3::new(3.,1.,z),w,h).unwrap();
    app.begin_transform(TransformKind::Copy);
    assert!(app.modeller.transform.as_ref().unwrap().copy_component.is_some());
    app.model_hover(x,y,w,h);
    assert!(app.placing_overlay(iced::Color::BLACK).unwrap().faces.is_empty());
    app.transform_click(x,y,w,h);
    app.model_hover(u,v,w,h);
    let preview = app.placing_overlay(iced::Color::BLACK).unwrap();
    assert!(!preview.faces.is_empty());
    assert_eq!(app.modeller.model.iter().count(),initial);
    app.escape_transform();
    app.escape_transform();
    assert!(!app.unsaved());
    app.begin_transform(TransformKind::Copy);
    app.transform_click(x,y,w,h);
    app.transform_click(u,v,w,h);
    let id = app.selected_modelled()[0];
    let e = app.modeller.model.get(id).unwrap();
    let Shape::Linear(axis) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!((axis.start.x - 7.15).abs() < 0.01, "{axis:?}");
    assert!(e.source.is_none());
    assert!(app.modeller.taken.is_empty());
    assert_eq!(app.modeller.model.iter().count(),initial+1);
}

#[test]
fn component_colours_and_distinct_buildings_survive_a_round_trip() {
    use crate::loaders::{Source,Progress};
    use serde_json::json;
    let bytes = serde_json::to_vec(&json!({
        "header":{"id":"a.ifcx","ifcxVersion":"ifcx_alpha","dataVersion":"1.0.0","author":"test@example.org","timestamp":"2026-11-07"},
        "imports":[],"schemas":{},"data":[
          {"path":"site","attributes":{"bsi::ifc::class":{"code":"IfcSite"}},"children":{"North":"a","South":"b"}},
          {"path":"a","attributes":{"bsi::ifc::class":{"code":"IfcBuilding"}},"children":{"Ground":"g1"}},
          {"path":"b","attributes":{"bsi::ifc::class":{"code":"IfcBuilding"}},"children":{"Ground":"g2"}},
          {"path":"g1","attributes":{"bsi::ifc::class":{"code":"IfcBuildingStorey"}}},
          {"path":"g2","attributes":{"bsi::ifc::class":{"code":"IfcBuildingStorey"}},"children":{"Sample":"m"}},
          {"path":"m","attributes":{"bsi::ifc::class":{"code":"IfcBuildingElementProxy"},
            "usd::usdgeom::mesh":{"points":[[0,0,0],[1,0,0],[0,1,0]],"faceVertexIndices":[2,0,1],
              "openaec::vertexRGBA8":[[1,2,3,255],[4,5,6,255],[7,8,9,255]]}}}
        ]
    })).unwrap();
    let read = |bytes| crate::loaders::load_with(&Source::Bytes{name:"a.ifcx".into(),data:std::sync::Arc::new(bytes)},&Progress::default()).unwrap();
    let model = read(bytes);
    let document = crate::document::Document::from_model(&model);
    assert_eq!(document.levels().len(),2);
    let mut out = Vec::new();
    crate::export::ifcx::write(&model,&document,"again.ifcx",&mut out).unwrap();
    let back = read(out);
    assert_eq!(back.project.level_branches.len(),2);
    assert_eq!(back.project.level_branches["g2"].building.as_ref().unwrap().1,"South");
    assert_eq!(back.layers[0].colors.as_ref().unwrap(),&vec![[7,8,9,255],[1,2,3,255],[4,5,6,255]]);
    assert!(back.project.spatial_containment.values().any(|path| path=="g2"));
}

#[test]
fn sa_selects_all_instances_of_every_selected_type_in_the_project_or_in_the_view() {
    use crate::app::ext::*;
    use crate::app::MenuItem;
    let mut app = open_typed(typed_file());
    let a = imported_beam(&app,10);
    let b = imported_beam(&app,11);
    app.select_modelled(a);
    let copies = app.transform_elements(&[a],&suite_modeller::transform::Map::Shift(glam::DVec3::Y*8.),true);
    let c = copies[0];
    // SA with one beam selected: it and its copy, not the beam of another type
    app.select_modelled(a);
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::SelectInstances,Language::English));
    let selected = app.selected_modelled();
    assert!(selected.len()==2 && selected.contains(&a) && selected.contains(&c) && !selected.contains(&b), "{selected:?}");
    // with beams of two types selected: all of both types
    app.select_modelled_all(&[a,b]);
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::SelectInstances,Language::English));
    let selected = app.selected_modelled();
    assert!(selected.contains(&a) && selected.contains(&b) && selected.contains(&c), "{selected:?}");
    // the copy hidden: in the view it is left out, in the entire project it is taken along
    app.select_modelled(c);
    let _ = app.update(Message::HideSelection);
    app.select_modelled(a);
    let _ = app.update(Message::ContextMenu(MenuItem::SelectInstancesInView));
    let selected = app.selected_modelled();
    assert!(selected.contains(&a) && !selected.contains(&c), "{selected:?}");
    let _ = app.update(Message::ContextMenu(MenuItem::SelectInstances));
    assert!(app.selected_modelled().contains(&c));
    // the letters S, A are that key
    assert!(suite_modeller::keys::PAIRS.iter().any(|(pair, key)| *pair == "sa" && *key == suite_modeller::keys::ModelKey::SelectInstances));
}

#[test]
fn making_and_removing_a_view_is_a_step_each() {
    let mut app = model();
    app.keep_model_history();
    let level = app.document.levels()[0].path.clone();
    let names = |app: &App| app.document.plans().iter().map(|p| p.name.clone()).chain(app.document.sections().iter().map(|s| s.name.clone())).collect::<Vec<_>>();
    let before = names(&app);
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Ceiling, "A view"));
    let made = names(&app);
    assert_eq!(made.len(), before.len() + 1);
    let view = app.document.plans().last().unwrap().path.clone();
    // on a sheet, and removed: it leaves the sheet too
    let _ = app.update(Message::NewSheet("Sheet"));
    let sheet = app.document.sheets()[0].path.clone();
    app.document.place_plan(&sheet, &view).unwrap();
    app.keep_model_history();
    let _ = app.update(Message::RemovePlan(view.as_str().into()));
    assert_eq!((names(&app), app.document.sheets()[0].views.len()), (before.clone(), 0));
    let _ = app.update(Message::Undo);
    assert_eq!((names(&app), app.document.sheets()[0].views.len()), (made.clone(), 1), "back, and on its sheet");
    let _ = app.update(Message::Redo);
    assert_eq!((names(&app), app.document.sheets()[0].views.len()), (before.clone(), 0));
    // back to before it was made: the view, the placing, the sheet
    while app.can_undo() {
        let _ = app.update(Message::Undo);
    }
    assert_eq!((names(&app), app.document.sheets().len()), (before.clone(), 0));
    let _ = app.update(Message::Redo);
    assert_eq!(names(&app), made);
}

#[test]
fn a_dependent_view_shares_its_marks_and_a_camera_looks_from_eye_height() {
    let mut app = model();
    app.keep_model_history();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Floor, "Plan"));
    let main = app.shown_view().unwrap().to_string();
    let _ = app.update(Message::NewDependentView);
    let part = app.shown_view().unwrap().to_string();
    assert!(part != main && app.document.main_view(&part) == Some(main.as_str()));
    // cropped it is alone in that; a text on it is on the whole plan too, and gone from both with one step back
    let _ = app.update(Message::CropPlan(part.as_str().into(), Some(([0.0; 2], [4.0; 2]))));
    assert!(app.document.plan(&main).unwrap().crop.is_none());
    let texts = |app: &App| [&main, &part].map(|v| app.document.plan(v).unwrap().notes.len());
    let _ = app.update(Message::NoteTool(true));
    let _ = app.update(Message::AddNote(part.as_str().into(), [1.0, 1.0], "a text".into()));
    assert_eq!(texts(&app), [1, 1]);
    let _ = app.update(Message::Undo);
    assert_eq!(texts(&app), [0, 0]);
    let _ = app.update(Message::Redo);
    assert_eq!(texts(&app), [1, 1]);
    // let go it stays as it is, and that is a step too
    let _ = app.update(Message::MakeIndependent(part.as_str().into()));
    assert_eq!((app.document.main_view(&part), texts(&app)), (None, [1, 1]));
    let _ = app.update(Message::Undo);
    assert_eq!(app.document.main_view(&part), Some(main.as_str()));
    // the camera: two clicks, no section
    let sections = app.document.sections().len();
    let _ = app.update(Message::CameraTool(true));
    assert!(app.camera_tool && app.section_tool);
    let _ = app.update(Message::NewSection([0.0, -5.0], [0.0, 0.0], "Section"));
    let view = app.document.views_3d().last().unwrap();
    assert_eq!((view.camera.eye, view.camera.target, view.camera.perspective), ([0.0, -5.0, 1.6], [0.0, 0.0, 1.6], true));
    assert!(app.document.sections().len() == sections && !app.camera_tool && !app.section_tool);
}

#[test]
fn appliances_are_put_on_a_circuit_of_a_board_with_its_schedule() {
    use crate::app::kinds::modeller::circuits::{CircuitField as F, CircuitMessage as M};
    use bim_core::{PointDef, PointRole};
    let mut app = model();
    app.modeller.in_modeller = true;
    app.annotates = true;
    let place = |app: &mut App, role: PointRole, x: f64| {
        let shape = Shape::Point(PointDef { at: glam::DVec3::new(x, 0.0, 1.0), rotation: 0.0, size: role.usual().0, opening: None, mirrored: false, role });
        let level = app.document.levels()[0].path.clone();
        app.add_element(if role == PointRole::Board { "Board" } else { "Thing" }, Some(level), shape).unwrap()
    };
    let (board, other) = (place(&mut app, PointRole::Board, 0.0), place(&mut app, PointRole::Board, 1.0));
    let lights = [3.0, 4.0].map(|x| place(&mut app, PointRole::Light, x));
    let outlet = place(&mut app, PointRole::Outlet, 5.0);
    app.keep_model_history();
    let pick = |app: &mut App, ids: &[ElementId]| {
        app.sel.clear();
        app.select_modelled_group(ids);
    };
    let typed = |app: &mut App, field: F, value: &str| {
        let _ = app.update(Message::Circuit(M::Typed(field, value.into())));
        let _ = app.update(Message::Circuit(M::Apply));
    };
    // two lights at once, on a board without circuits: it gets its first
    pick(&mut app, &lights);
    typed(&mut app, F::Watts, "120");
    let _ = app.update(Message::Circuit(M::Board(Some(board))));
    assert_eq!(app.modeller.model.circuit_load(board), [(240.0, 2)]);
    assert_eq!(app.selected_modelled(), lights);
    assert_ne!(app.modeller.model.get(board).unwrap().name, app.modeller.model.get(other).unwrap().name, "its schedule goes by its name");
    // a second circuit, for the outlet
    pick(&mut app, &[board]);
    typed(&mut app, F::Name(1), "Lights");
    let _ = app.update(Message::Circuit(M::Add));
    pick(&mut app, &[outlet]);
    typed(&mut app, F::Watts, "3700");
    let _ = app.update(Message::Circuit(M::Board(Some(board))));
    let _ = app.update(Message::Circuit(M::Number(2)));
    assert_eq!(app.modeller.model.circuit_load(board), [(240.0, 2), (3700.0, 1)]);
    assert!(app.circuit_rows(app.theme.palette(), Language::English).is_some());
    pick(&mut app, &[board]);
    let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 1000.0));
    assert!(ui.find("Make circuit schedule").is_ok(), "the board lists its circuits");
    drop(ui);
    // the schedule: a row a circuit, only of this board
    let _ = app.update(Message::Circuit(M::Schedule));
    let rows: Vec<String> = app.schedules[app.active_schedule.unwrap()].rows.iter().map(|r| r.cells.iter().map(|c| c.clone().unwrap_or_default()).collect::<Vec<_>>().join("|")).collect();
    assert_eq!(rows, ["1|Lights|16 A|2|240", "2||16 A|1|3700", "Total|||3|3940"]);
    // a plan of the services has the wire of each: from the board past what is on it
    let level = app.document.levels()[0].path.clone();
    let plan = app.document.add_plan_of(&level, crate::document::PlanKind::Floor, "Floor").unwrap();
    app.tag_plans();
    let drawn = |app: &App| app.document.plan(&plan).unwrap().symbols.len();
    let before = drawn(&app);
    app.document.set_view_drawing(&plan, Some("services-plan".into()));
    app.tag_plans();
    assert_eq!(drawn(&app) - before, 3 * 12, "from the board to the first light, to the second, and from the board to the outlet");
    let name = app.modeller.model.get(board).unwrap().name.clone();
    let said: Vec<&str> = app.document.plan(&plan).unwrap().tags.iter().map(|t| t.text.as_str()).collect();
    assert!([1, 2].iter().all(|n| said.contains(&format!("{name} · {n}").as_str())), "{said:?}");
}

/// A block 0.4 m square from `low` to `high` as an IFCX mesh.
fn block(low: f64, high: f64) -> serde_json::Value {
    let points: Vec<[f64; 3]> = [low, high].into_iter().flat_map(|z| [[0.0, 0.0, z], [0.4, 0.0, z], [0.4, 0.4, z], [0.0, 0.4, z]]).collect();
    serde_json::json!({ "points": points, "faceVertexIndices": [0,2,1, 0,3,2, 4,5,6, 4,6,7, 0,1,5, 0,5,4, 1,2,6, 1,6,5, 2,3,7, 2,7,6, 3,0,4, 3,4,7] })
}

#[test]
fn a_section_shows_the_head_of_a_library_pile_until_it_is_cut_off() {
    use crate::app::common::phases::PhaseMessage as M;
    use crate::document::phases::{PhaseShow, CUT_OFF};
    let file = serde_json::json!({ "header": {"id": "pile", "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "author": "test", "timestamp": "2026-12-25"}, "imports": [], "schemas": {}, "data": [
        {"path": "/p", "children": {"paal": "/p/paal", "paalkop": "/p/paalkop"}, "attributes": {"bsi::ifc::class": {"code": "IfcPile"}, "bsi::ifc::prop::Name": "P1"}},
        {"path": "/p/paal", "attributes": {"usd::usdgeom::mesh": block(-5.0, 0.0)}},
        {"path": "/p/paalkop", "attributes": {"openaec::library::phase": {"demolished": "cut-off"}, "usd::usdgeom::mesh": block(0.0, 0.5)}}
    ]});
    let source = crate::loaders::Source::Bytes { name: "pile.ifcx".into(), data: std::sync::Arc::new(file.to_string().into_bytes()) };
    let mut app = model();
    app.add_model(std::sync::Arc::new(crate::loaders::load_with(&source, &Default::default()).unwrap()));
    assert_eq!(app.document.phases(), ["Existing", "Pile driving", "New"]);
    // a plan that cuts at 0.2 m, through the head
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Floor, "Plan"));
    let view = app.shown_view().unwrap().to_string();
    assert!(app.document.set_cut(&view, 0.2));
    let cut = |app: &mut App| {
        app.cuts.clear();
        app.cut_view(&view);
        app.cuts[&view].fills.len()
    };
    assert!(cut(&mut app) > 0, "without a phase it is there");
    let _ = app.update(Message::Phase(M::View(Some("Pile driving".into()))));
    let _ = app.update(Message::Phase(M::Show(PhaseShow::After)));
    assert!(cut(&mut app) > 0, "driven, with its head");
    let _ = app.update(Message::Phase(M::View(Some("New".into()))));
    assert_eq!(cut(&mut app), 0, "the head is cut off");
    // cut off in another phase: the user says which
    let _ = app.update(Message::Phase(M::Names("Existing, Pile driving, New, Finish".into())));
    let _ = app.update(Message::Phase(M::Apply));
    let _ = app.update(Message::Phase(M::Work(CUT_OFF, "Finish".into())));
    assert!(cut(&mut app) > 0, "not cut off yet");
    let _ = app.update(Message::Phase(M::View(Some("Finish".into()))));
    assert_eq!(cut(&mut app), 0);
}

#[test]
fn a_view_shows_the_phase_it_stands_in() {
    use crate::app::common::phases::PhaseMessage as M;
    use crate::document::phases::{PhaseLook, PhaseShow};
    let mut app = model();
    for x in [0.0, 5.0] {
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    }
    app.keep_model_history();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Floor, "Plan"));
    let view = app.shown_view().unwrap().to_string();
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::Phase(M::Gone(Some("New".into()))));
    let phase = |app: &App, id| app.modeller.model.get(ElementId(id)).unwrap().phase.clone();
    let (existing, new) = (Some("Existing".to_string()), Some("New".to_string()));
    assert_eq!((phase(&app, 1).made, phase(&app, 1).gone), (existing.clone(), new.clone()), "what goes was there");
    assert!(app.phase_rows(app.theme.palette(), Language::English).is_some());
    // the view stands in no phase: all as it is
    assert!(app.phased_elements(&view).is_empty());
    let _ = app.update(Message::Phase(M::View(new.clone())));
    assert_eq!(app.phased_elements(&view), [(ElementId(1), PhaseLook::Goes)]);
    let _ = app.update(Message::Phase(M::Show(PhaseShow::After)));
    assert_eq!(app.phased_elements(&view), [(ElementId(1), PhaseLook::Hidden)]);
    // cut, the wall that goes is not there
    let faces = |app: &mut App| {
        app.cuts.clear();
        app.cut_view(&view);
        let mut of: Vec<u64> = app.cuts[&view].fills.iter().filter_map(|f| f.element).collect();
        of.sort();
        of.dedup();
        of
    };
    assert_eq!(faces(&mut app), [2]);
    let _ = app.update(Message::Undo);
    assert_eq!(app.phased_elements(&view), [(ElementId(1), PhaseLook::Goes)]);
    assert_eq!(faces(&mut app), [1, 2]);
    // a phase called otherwise is so for its elements and views
    let _ = app.update(Message::Phase(M::Names("Existing, Extension".into())));
    let _ = app.update(Message::Phase(M::Apply));
    assert_eq!((phase(&app, 1).gone.as_deref(), app.document.view_phase(&view).unwrap().phase.as_str()), (Some("Extension"), "Extension"));
    // drawn in a view of an earlier phase it is made in that
    let _ = app.update(Message::Phase(M::View(existing.clone())));
    let id = app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(9.0, 0.0), end: DVec2::new(9.0, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    assert_eq!(phase(&app, id.0).made, existing);
}

#[test]
fn a_drawing_shows_no_more_of_an_element_than_the_phase_it_is_made_in_says() {
    use crate::app::common::phases::PhaseMessage as M;
    use crate::hatching::Whole;
    use bim_library::template::Detail;
    let mut app = model();
    for x in [0.0, 5.0] {
        app.add_element("Wall", None, Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })).unwrap();
    }
    app.keep_model_history();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Floor, "Plan"));
    let view = app.shown_view().unwrap().to_string();
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::Phase(M::Made("Existing".into())));
    let shows = |app: &mut App| {
        app.tag_plans();
        let job = app.cut_job(&view).expect("a cut");
        let scene = app.model.clone().unwrap();
        let of = |id| app.modeller.shown.and_then(|_| scene.element_with_key(crate::model::ElementKey { model: 0, source: id })).and_then(|id| job.looks.as_ref()?.get(&id)?.whole);
        [of(1), of(2)]
    };
    assert_eq!(shows(&mut app), [None, None]);
    // what is there is worked out to its outline; the view itself stands in no phase
    let _ = app.update(Message::Phase(M::Detail("Existing".into(), Some(Detail::Outline))));
    assert_eq!(shows(&mut app), [Some(Whole::Plain), None]);
    // as many layers as the drawing shows already: nothing to change
    let _ = app.update(Message::Phase(M::Detail("Existing".into(), Some(Detail::Layers))));
    assert_eq!(shows(&mut app), [None, None]);
    let _ = app.update(Message::Undo);
    assert_eq!((app.document.phase_detail("Existing"), shows(&mut app)), (Some(Detail::Outline), [Some(Whole::Plain), None]));
    // the view says itself how much it shows
    let _ = app.update(Message::ViewLook(view.as_str().into(), crate::drawing::view_look::Field::Detail, "layers".into()));
    assert_eq!(shows(&mut app), [None, None]);
}

#[test]
fn an_own_schedule_adds_up_what_a_formula_makes_and_follows_the_model() {
    use crate::app::common::own_schedules::{OwnField, OwnScheduleMessage as M};
    let mut app = model();
    app.library.add_buildup(bim_library::BuildUp::new("own.wall", Role::Wall, vec![bim_library::Layer::new("concrete", 0.2)])).unwrap();
    let kind = BuildUpDef::from_library(&app.library, "own.wall");
    let wall = |x: f64, length: f64| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, length), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None }.with_build_up(kind.clone()));
    for (x, length) in [(0.0, 4.0), (5.0, 6.0)] {
        app.add_element("Wall", None, wall(x, length)).unwrap();
    }
    let _ = floor(&mut app, "Floor", 20.0, None);
    app.select_modelled(ElementId(1));
    let _ = app.update(Message::OwnSchedule(M::New));
    let table = |app: &App| {
        let s = &app.schedules[app.active_schedule.expect("its table shows")];
        s.rows.iter().map(|r| r.cells.iter().map(|c| c.clone().unwrap_or_default()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>()
    };
    // of the walls alone; both are of one type, so they are one row
    let (view, own) = app.shown_own_schedule().unwrap();
    assert_eq!((own.kinds.len(), app.schedules[app.active_schedule.unwrap()].rows[0].elements.clone()), (1, vec![1, 2]));
    assert!(table(&app)[0].ends_with("|2"), "{:?}", table(&app));
    app.keep_model_history();
    let _ = app.update(Message::OwnSchedule(M::Add("=[Length]*[Height]".into())));
    assert!(table(&app)[0].ends_with("|2|30"), "{:?}", table(&app));
    // one step back, and forward again
    let _ = app.update(Message::Undo);
    assert!(table(&app)[0].ends_with("|2"));
    let _ = app.update(Message::Redo);
    assert!(table(&app)[0].ends_with("|2|30"));
    // a heading typed is taken over with Enter
    let _ = app.update(Message::OwnSchedule(M::Typed(OwnField::Heading(2), "m²".into())));
    let _ = app.update(Message::OwnSchedule(M::Apply));
    assert_eq!(app.schedules[app.active_schedule.unwrap()].columns[2], "m²");
    // a wall more is in it at once, and on the drawing of its view
    app.add_element("Wall", None, wall(9.0, 1.0)).unwrap();
    assert!(table(&app)[0].ends_with("|3|33"), "{:?}", table(&app));
    assert!(app.document.plan(&view).unwrap().tags.iter().any(|n| n.text == "33"));
    // renamed it is the same schedule still
    let n = app.schedules.len();
    let _ = app.update(Message::OwnSchedule(M::Typed(OwnField::Name, "Walls".into())));
    let _ = app.update(Message::OwnSchedule(M::Apply));
    assert_eq!((app.schedules.len(), app.schedules[app.active_schedule.unwrap()].name.as_str()), (n, "Walls"));
    assert!(app.own_schedule_pane(app.theme.palette(), Language::English).is_some());
    // taken away its table goes too, and the step back brings it again
    let rows = |app: &App| app.schedules.iter().find(|s| s.name == "Walls").map(|s| s.rows.iter().map(|r| (r.cells.clone(), r.elements.clone())).collect::<Vec<_>>());
    let before = rows(&app);
    assert!(before.as_ref().is_some_and(|r| !r.is_empty()));
    let _ = app.update(Message::RemovePlan(view.as_str().into()));
    assert_eq!((app.schedules.len(), app.active_schedule), (n - 1, None));
    let _ = app.update(Message::Undo);
    assert_eq!(rows(&app), before);
    // and it is kept with the project
    let nodes = serde_json::to_string(&app.document.ifcx_drawing_nodes()).unwrap();
    assert!(nodes.contains("=[Length]*[Height]") && nodes.contains("m²"));
}

#[test]
fn purging_takes_out_the_types_no_element_has_in_one_step() {
    use crate::app::LibrariesMessage;
    use bim_library::{BuildUp, Layer};
    let mut app = model();
    for id in ["own.wall.1", "own.wall.2"] {
        app.library.add_buildup(BuildUp::new(id, Role::Wall, vec![Layer::new("concrete", 0.2)])).unwrap();
    }
    let build = BuildUpDef::from_library(&app.library, "own.wall.1").unwrap();
    let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::X * 4.0, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
    app.add_element("Wall", None, Shape::Planar(wall.with_build_up(Some(build)))).unwrap();
    app.keep_model_history();
    let before = app.library.clone();
    let _ = app.update(Message::Libraries(LibrariesMessage::Purge));
    assert!(app.library.buildup("own.wall.1").is_some() && app.library.buildup("own.wall.2").is_none());
    assert!(matches!(&app.status, crate::app::Status::Loaded(said) if said.contains('1')));
    let _ = app.update(Message::Undo);
    assert_eq!(app.library, before);
}

#[test]
fn ma_gives_the_type_of_one_element_to_those_picked_after_it() {
    use crate::app::ext::*;
    use suite_app::app::common::element_tree::TreeMessage;
    let mut app = open_typed(typed_file());
    let [a, b] = [10, 11].map(|local| imported_beam(&app, local));
    // (a column stays an element of its file)
    let column = ElementId(u64::MAX);
    let shown = |app: &mut App, id: ElementId| {
        if id == column {
            return app.model.as_ref().unwrap().element_with_key(crate::model::ElementKey { model: 0, source: 12 }).unwrap();
        }
        app.select_modelled(id);
        let crate::selection::Pickable::Element(shown) = app.sel.items()[0] else { panic!("an element") };
        app.sel.clear();
        shown
    };
    let pick = |app: &mut App, id: ElementId| {
        let id = shown(app, id);
        let _ = app.update(Message::ElementTree(TreeMessage::Element(id)));
    };
    let key = |app: &mut App, id: ElementId| {
        let id = shown(app, id);
        app.instance_type_key(id).unwrap()
    };
    let (wide, small, square) = (key(&mut app, a), key(&mut app, b), key(&mut app, column));
    assert_ne!(wide, small);
    let _ = app.update(Message::MatchType);
    assert!(app.match_hint(Language::English).unwrap().contains("has the type"));
    pick(&mut app, a);
    assert_eq!(app.modeller.matching.as_ref().unwrap().from, Some(wide.clone()));
    assert!(app.sel.is_empty());
    // a column is no beam: it keeps its own, and the banner says why
    pick(&mut app, column);
    assert!(app.match_hint(Language::English).unwrap().contains("another sort"));
    assert_eq!(key(&mut app, column), square);
    pick(&mut app, b);
    assert_eq!(key(&mut app, b), wide);
    // the tool stays on until Escape, and one step takes the change back
    assert!(app.modeller.matching.is_some());
    let _ = app.update(Message::Escape);
    assert!(app.modeller.matching.is_none());
    let _ = app.update(Message::Undo);
    assert_eq!(key(&mut app, b), small);
    // with an element selected it is the one that says the type, and another tool ends this one
    app.select_modelled(b);
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::MatchType, Language::English));
    assert_eq!(app.modeller.matching.as_ref().unwrap().from, Some(small));
    let _ = app.update(Message::SplitTool);
    assert!(app.modeller.matching.is_none() && app.modeller.split);
}

#[test]
fn context_selects_the_current_type_and_cs_keeps_a_pile_upright() {
    use crate::app::ext::*;
    use crate::app::MenuItem;
    let mut app = open_typed(typed_file());
    let a = imported_beam(&app,10);
    let b = imported_beam(&app,11);
    app.select_modelled(a);
    let copies = app.transform_elements(&[a],&suite_modeller::transform::Map::Shift(glam::DVec3::Y*8.),true);
    assert_eq!(copies.len(),1);
    app.select_modelled(a);
    let _ = app.update(Message::ContextMenu(MenuItem::SelectInstances));
    let selected = app.selected_modelled();
    assert_eq!(selected.len(),2);
    assert!(selected.contains(&a) && selected.contains(&copies[0]) && !selected.contains(&b));
    app.select_modelled(a);
    let _ = app.update(Message::ContextMenu(MenuItem::CreateSimilar));
    let beam = app.modeller.tool.unwrap().0;
    assert_eq!(beam,ModelTool::Linear(bim_core::LinearKind::Beam));
    assert!(app.modeller.placement.of(beam).kind.is_some());
    app.select_tool();
    pick_file(&mut app,13);
    let before = app.instance_key().unwrap();
    let _ = app.update(Message::ModelKey(suite_modeller::keys::ModelKey::CreateSimilar,Language::English));
    let (tool,word) = app.modeller.tool.unwrap();
    assert_eq!(tool,ModelTool::Linear(bim_core::LinearKind::Pile));
    assert_eq!(tool.clicks(),1);
    let settings = app.modeller.placement.of(tool);
    assert_eq!(settings.kind.as_deref(),Some(before.1.as_str()));
    assert_eq!(settings.height,Some(8.));
    app.model_point(tool,word,None,glam::DVec3::new(12.,3.,0.));
    let pile = app.modeller.model.iter().find(|e|e.pile().is_some()).unwrap().id;
    app.select_tool();
    app.select_modelled(pile);
    let _ = app.update(Message::ContextMenu(MenuItem::SelectInstances));
    assert_eq!(app.sel.items().len(),2);
}

#[test]
fn three_d_grid_labels_can_be_hidden_without_losing_the_grid_or_levels() {
    let mut file = typed_file();
    file.project.levels.push(("Ground".into(),0.));
    for x in [0.,3.,6.] {
        file.project.grids.push(crate::model::GridLine { name:format!("{x}"),a:[x,0.,0.],b:[x,8.,0.], rise: 0.0, bare: [false; 2] });
    }
    let mut app = open_typed(file);
    assert!(app.grid_dims);
    assert!(!app.grid_dimensions().is_empty());
    let _ = app.update(Message::ToggleGridDims);
    assert!(app.grid_dimensions().is_empty());
    assert_eq!(app.datums().len(),3);
    let _ = app.update(Message::ToggleLevels3d);
    assert_eq!(app.datums().len(),7);
    let _ = app.update(Message::ToggleGrids);
    assert_eq!(app.datums().len(),4);
    let _ = app.update(Message::ToggleLevels3d);
    assert!(app.datums().is_empty());
}

#[test]
fn tab_on_an_imported_floor_edits_the_profile_in_one_undo_step() {
    use crate::app::ext::*;
    let mut layer = take_over::boxed(31, [0., 0., -2.85], [5., 4., -2.6]);
    layer.name = "Floors".into();
    layer.props = vec![(31, serde_json::json!({"Class":"IfcSlab","category":"Floors",
        "type":"Concrete_250","materials":"C20/25","SourceDocument":"doc","SourceElementId":"31"}).to_string())];
    let mut app = open_typed(crate::model::Model::new("floor.ifcx".into(), "IFCX", vec![layer]));
    pick_file(&mut app,31);
    let kind = app.type_choices(Language::English).unwrap().held.unwrap();
    let _ = app.update(Message::EditProfile);
    assert!(!app.editing_mesh());
    assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(),4);
    let _ = app.update(Message::Escape);
    assert!(app.modeller.sketch.is_none());
    assert!(app.modeller.taken.is_empty());
    assert!(!app.unsaved());
    let _ = app.update(Message::SketchEdit);
    assert!(app.modeller.sketch.is_some());
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.taken.is_empty() && !app.unsaved());
    let _ = app.update(Message::EditMode);
    let sketch = app.modeller.sketch.as_mut().unwrap();
    sketch.segments[0].a.x -= 0.1;
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.as_ref().unwrap().error.is_some());
    assert!(app.modeller.taken.is_empty());
    let sketch = app.modeller.sketch.as_mut().unwrap();
    sketch.segments[0].a.x += 0.1;
    for segment in &mut sketch.segments {
        if segment.a.x == 5. { segment.a.x += 0.5; }
        if segment.b.x == 5. { segment.b.x += 0.5; }
    }
    let _ = app.update(Message::EditProfile);
    assert!(app.modeller.sketch.is_none());
    let id = app.selected_modelled()[0];
    assert_eq!(held(&app,id),Some(kind));
    assert_eq!(app.modeller.taken.len(),1);
    let e = app.modeller.model.get(id).unwrap();
    assert_eq!(e.source.as_ref().unwrap()["SourceElementId"],"31");
    let Shape::Planar(slab) = e.shape_in_project(&app.modeller.model.grid) else { panic!() };
    assert!(matches!(slab.form, PlanarForm::Slab { outline, top, .. }
        if top == -2.6 && outline.iter().filter(|p| p.x == 5.5).count() == 2));
    let _ = app.update(Message::Undo);
    assert!(app.modeller.taken.is_empty());
    pick_file(&mut app,31);
    let _ = app.update(Message::Redo);
    assert_eq!(app.modeller.taken.len(),1);
}

#[test]
fn floor_sketch_keeps_an_inner_ring_and_refuses_an_incomplete_cap() {
    let mut layer = take_over::boxed(31, [0.,0.,0.], [6.,5.,0.2]);
    layer.props = vec![(31,serde_json::json!({"Class":"IfcSlab","type":"Slab"}).to_string())];
    layer.positions = [0.,0.2].into_iter().flat_map(|z| {
        [[0.,0.],[6.,0.],[6.,5.],[0.,5.],[2.,2.],[3.,2.],[3.,3.],[2.,3.]]
            .into_iter().flat_map(move |[x,y]| [x,y,z])
    }).collect();
    layer.indices.clear();
    for i in 0..4 {
        let j = (i+1)%4;
        for [a,b,c,d] in [[i,j,j+4,i+4],[i+8,i+12,j+12,j+8],[i,i+8,j+8,j],[i+4,j+4,j+12,i+12]] {
            layer.indices.extend([a,b,c,a,c,d]);
        }
    }
    layer.elements[0].2 = layer.indices.len() as u32;
    for incomplete in [false,true] {
        if incomplete { layer.indices.drain(6..9); layer.elements[0].2 -= 3; }
        let mut app = open_typed(crate::model::Model::new("floor.ifcx".into(),"IFCX",vec![layer.clone()]));
        pick_file(&mut app,31);
        let _ = app.update(Message::EditProfile);
        assert!(app.modeller.edit.is_none());
        if incomplete {
            assert!(app.modeller.sketch.is_none() && app.modeller.taken.is_empty());
        } else {
            assert_eq!(app.modeller.sketch.as_ref().unwrap().segments.len(),8);
            for edge in &mut app.modeller.sketch.as_mut().unwrap().segments {
                if edge.a.x == 6. { edge.a.x += 0.1; }
                if edge.b.x == 6. { edge.b.x += 0.1; }
            }
            let _ = app.update(Message::EditProfile);
            let e = app.modeller.model.get(app.selected_modelled()[0]).unwrap();
            assert!(matches!(&e.shape, Shape::Planar(PlanarDef { form:PlanarForm::Slab { holes, .. }, .. }) if holes.len()==1));
        }
    }
}

/// Exercise a real project in memory. The file is never written to.
#[test]
#[ignore = "requires BIM_FLOOR_IFCX with horizontal floors"]
fn check_floor_profiles_in_project() {
    use crate::app::ext::*;
    use crate::loaders::{Source,Progress};
    let path = std::env::var_os("BIM_FLOOR_IFCX").unwrap();
    let mut file = crate::loaders::load_with(&Source::File(path.into()),&Progress::default()).unwrap();
    file.complete();
    let mut app = open_typed(file);
    let scene = app.model.clone().unwrap();
    let floors: Vec<_> = scene.props.keys().copied().filter(|&id|
        scene.element_props(id).iter().any(|(k,v)| k=="category" && v=="Floors")).collect();
    assert!(!floors.is_empty());
    let mut count = 0;
    let mut floors = floors;
    floors.sort_unstable();
    for shown in floors {
        app.click(Some(crate::selection::Pickable::Element(shown)), false);
        assert!(app.wants_tab());
        let _ = app.update(Message::EditProfile);
        let sketch = app.modeller.sketch.as_ref().expect("floor contour");
        assert!((sketch.top - scene.element_bounds(shown).unwrap().max[2] as f64).abs() < 1e-5);
        println!("Floor {shown}, {} edges at {:.3} m",sketch.segments.len(),sketch.top);
        assert!(!app.editing_mesh());
        let _ = app.update(Message::SketchCancel);
        assert!(app.modeller.taken.is_empty());
        count += 1;
    }
    let kind = app.type_choices(Language::English).unwrap().held.unwrap();
    let _ = app.update(Message::EditProfile);
    for edge in &mut app.modeller.sketch.as_mut().unwrap().segments {
        edge.a.x += 0.125;
        edge.b.x += 0.125;
    }
    let _ = app.update(Message::EditProfile);
    let id = app.selected_modelled()[0];
    assert_eq!(held(&app,id).as_deref(),Some(kind.as_str()));
    let mut bytes=Vec::new();
    crate::export::ifcx::write(app.model.as_ref().unwrap(),&app.document_now(),"again.ifcx",&mut bytes).unwrap();
    let back = crate::loaders::load_with(&Source::Bytes{name:"again.ifcx".into(),data:std::sync::Arc::new(bytes)},&Progress::default()).unwrap();
    let again = open_typed(back);
    assert_eq!(again.modeller.model.get(id).unwrap().shape,app.modeller.model.get(id).unwrap().shape);
    assert_eq!(held(&again,id).as_deref(),Some(kind.as_str()));
    assert_eq!(again.model.as_ref().unwrap().props.len(),scene.props.len());
    println!("{count} profiles checked and one edited floor reopened");
    let _ = app.update(Message::Undo);
    assert!(app.modeller.taken.is_empty());
    let level = app.document.levels()[0].path.clone();
    let paths: Vec<_> = (0..8).map(|_|app.document.add_plan(&level).unwrap()).collect();
    for path in &paths { app.cut_view(path); }
    let t = std::time::Instant::now();
    for _ in 0..10 {
        let _ = app.update(Message::ModelVisible(0,false));
        let _ = app.update(Message::ModelVisible(0,true));
    }
    println!("20 visibility changes in {:?} excluding rendering",t.elapsed());
    assert!(app.cuts.is_empty());
}

mod surfaces;

/// Exercise the projected pick path and saved annotation references on an existing drawing.
#[test]
#[ignore = "requires BIM_DRAWING_IFCX with imported pile graphics and a structural plan"]
fn imported_view_workflow() {
    use crate::app::drawings::marks::MarkPick;
    use crate::app::ext::*;
    use crate::loaders::{Progress, Source};
    let path = std::env::var_os("BIM_DRAWING_IFCX").unwrap();
    let mut file =
        crate::loaders::load_with(&Source::File(path.into()), &Progress::default()).unwrap();
    file.complete();
    let mut app = open_typed(file);
    let plans = app.document.plans();
    for p in plans.iter().filter(|p| p.kind.structural()) {
        println!(
            "{}: {} heads, {} tags, {} notes, {} lines",
            p.name,
            p.symbol_hits.len(),
            p.tags.len(),
            p.notes.len(),
            p.lines.len()
        );
    }
    let plan = plans.iter().max_by_key(|p| p.symbol_hits.len()).unwrap();
    assert!(!plan.symbol_hits.is_empty());
    let path = plan.path.clone();
    let hit = plan.symbol_hits.last().unwrap().clone();
    let initial = plan.tags.last().unwrap().clone();
    let k = plan.notes.len() + plan.tags.len() - 1;
    app.open_plan(&path);
    app.finish_animation();
    let px = app
        .screen(1000., 800.)
        .project(app.drawing_frame(&path).unwrap().world(hit.centre))
        .unwrap();
    app.pick(px.x, px.y, 1000., 800., false);
    assert_eq!(app.selected.and_then(|s| s.1), Some(hit.element));
    use iced::{keyboard, mouse, widget::canvas, Point, Rectangle, Size};
    use crate::app::drawings::marks::MarksState;
    app.pick_mark(Some(MarkPick::Note(k)));
    for shortcut in ["g", "mv"] {
        let layer = app.marks_layer(app.theme.palette(), Language::English).unwrap();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000., 800.));
        let mut state = MarksState::default();
        let mut send = |event, at| {
            canvas::Program::update(&layer, &mut state, &event, bounds, mouse::Cursor::Available(at))
                .expect("tag move handles the event").into_inner().0
        };
        let start = Point::new(500., 400.);
        for c in shortcut.chars() {
            let key = keyboard::Key::Character(c.to_string().into());
            let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: key.clone(), modified_key: key,
                physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                location: keyboard::Location::Standard, modifiers: keyboard::Modifiers::empty(),
                text: None, repeat: false,
            });
            assert!(send(event, start).is_none());
        }
        let press = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        if shortcut == "mv" { assert!(send(press.clone(), start).is_none()); }
        let msg = send(press, Point::new(515., 395.)).unwrap();
        assert!(matches!(&msg, Message::ShiftMark(_, MarkPick::Note(index), _) if *index == k));
        let before = app.document.plan(&path).unwrap().tags.last().unwrap().at;
        let _ = app.update(msg);
        let after = app.document.plan(&path).unwrap().tags.last().unwrap().at;
        assert!(after[0] > before[0] && after[1] > before[1]);
    }
    let moved = app.document.plan(&path).unwrap().tags.last().unwrap().at;
    app.pick_mark(None);
    app.pick(px.x, px.y, 1000., 800., false);
    assert!(app.begin_grab_objects());
    assert!(app.moving_imported());
    app.grab_to(px.x, px.y, 1000., 800.);
    app.grab_to(px.x + 30., px.y, 1000., 800.);
    app.put_down();
    let plan = app.document.plan(&path).unwrap();
    let after = plan.symbol_hits.last().unwrap();
    println!("moved {:?} to {:?}", hit.centre, after.centre);
    assert!((after.centre[0] - hit.centre[0]).abs() > 0.01);
    assert!(
        (plan.tags.last().unwrap().at[0] - moved[0] - after.centre[0] + hit.centre[0]).abs() < 1e-5
    );
    let mut bytes = Vec::new();
    crate::export::ifcx::write(
        app.model.as_ref().unwrap(),
        &app.document_now(),
        "drawing.ifcx",
        &mut bytes,
    )
    .unwrap();
    let mut file = crate::loaders::load_with(
        &Source::Bytes {
            name: "drawing.ifcx".into(),
            data: std::sync::Arc::new(bytes),
        },
        &Progress::default(),
    )
    .unwrap();
    file.complete();
    let reopened = open_typed(file);
    let restored = reopened.document.plan(&path).unwrap();
    assert_eq!(restored.symbol_hits.len(), plan.symbol_hits.len());
    let saved = restored
        .tags
        .iter()
        .find(|n| n.text == initial.text)
        .unwrap();
    assert!(glam::DVec2::from(saved.at).distance(plan.tags.last().unwrap().at.into()) < 1e-4);
    let path = app
        .document
        .plans()
        .iter()
        .find(|p| {
            p.kind.structural() && !p.kind.looks_up() && p.presentation["memberLabels"].is_array()
        })
        .unwrap()
        .path
        .clone();
    app.open_plan(&path);
    app.finish_animation();
    let plan = app.document.plan(&path).unwrap();
    assert!(!plan.tags.iter().any(|n| n.text.contains(" top ")));
    let mut beams = 0;
    let candidates: Vec<_> = app
        .modeller
        .model
        .iter()
        .filter_map(|e| {
            let Shape::Linear(l) = e.shape_in_project(&app.modeller.model.grid) else {
                return None;
            };
            if e.linear_kind() != Some(bim_core::LinearKind::Beam) {
                return None;
            }
            Some((e.id, l.start.as_vec3(), l.end.as_vec3()))
        })
        .collect();
    let total = candidates.len();
    'beam: for (id, start, end) in candidates {
        let mut stack = Vec::new();
        for t in [0.5, 0.27, 0.73] {
            let Some(px) = app.screen(1000., 800.).project(start.lerp(end, t)) else {continue};
            app.click(None, false);
            for _ in 0..8 {
                app.pick(px.x, px.y, 1000., 800., false);
                if app.selected_modelled() == [id] {
                    beams += 1;
                    if t != 0.5 { println!("{id:?} picked at {t}"); }
                    continue 'beam;
                }
                stack.push((app.selected,app.picked_grid));
            }
        }
        println!("occluded {id:?} {start:?} {end:?} stack {stack:?}");
    }
    println!("picked {beams}/{total} beams");
    assert_eq!(beams, total);
    let plan = app.document.plan(&path).unwrap();
    let host = bim_core::ElementId(plan.presentation["memberLabels"][0]["id"].as_u64().unwrap());
    let tag = plan.tags[0].clone();
    app.shift_mark(&path, MarkPick::Note(plan.notes.len()), [0.2, 0.]);
    let delta = glam::DVec3::new(0.1, 0., 0.);
    app.transform_elements(
        &[host],
        &suite_modeller::transform::Map::Shift(delta),
        false,
    );
    let now = app.document.plan(&path).unwrap();
    assert!((now.tags[0].at[0] - tag.at[0] - 0.3).abs() < 1e-5);
}

#[test]
fn a_dimension_type_holds_its_unit_and_its_name_for_every_dimension_of_it() {
    use crate::app::marks::{LookEdit, MarkPick};
    use crate::document::DimensionUnit;
    let (mut app, plan) = plan_with_marks();
    assert!(app.document.add_dimension(&plan, [0.0, 1.0], [1.5, 1.0]));
    // a type of its own, that both have
    app.pick_mark(Some(MarkPick::Dimension(0)));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Duplicate));
    app.pick_mark(Some(MarkPick::Dimension(1)));
    let _ = app.update(Message::TypeSelect(TypeSelectMessage::Pick(Some("Standard 2".into()))));
    assert_eq!(dimension_style(&app, &plan), 2);
    let figures = |app: &App| app.document.view_marks(&plan).unwrap().0.iter().map(|d| app.document.dimension_style(d.style).figure(d.length())).collect::<Vec<_>>();
    assert_eq!(figures(&app), ["4000", "1500"]);
    let _ = app.update(Message::DimensionLook(LookEdit::Unit(DimensionUnit::Centimetres)));
    assert_eq!(figures(&app), ["400.0", "150.0"], "both are of the type");
    let _ = app.update(Message::DimensionLook(LookEdit::Decimals(0)));
    assert_eq!(figures(&app), ["400", "150"]);
    app.undo_step();
    assert_eq!(figures(&app), ["400.0", "150.0"], "one step back");
    app.undo_step();
    assert_eq!(figures(&app), ["4000", "1500"]);
    // its name; one that another type has is refused
    app.pick_mark(Some(MarkPick::Dimension(0)));
    let _ = app.update(Message::DimensionTypeName("Standard".into()));
    let _ = app.update(Message::DimensionTypeNameApply);
    assert_eq!(app.document.dimension_style(2).name, "Standard 2");
    let _ = app.update(Message::DimensionTypeName("Vormmaten".into()));
    let _ = app.update(Message::DimensionTypeNameApply);
    assert_eq!(app.document.dimension_style(2).name, "Vormmaten");
    assert_eq!(dimension_style(&app, &plan), 2, "the dimension keeps its type");
    app.undo_step();
    assert_eq!(app.document.dimension_style(2).name, "Standard 2");
}

#[test]
fn witness_lines_are_added_and_taken_away_one_step_each_until_escape() {
    use crate::app::marks::{witness_at, witness_click, MarkPick};
    let (mut app, plan) = plan_with_marks();
    let view: std::sync::Arc<str> = plan.as_str().into();
    app.pick_mark(Some(MarkPick::Dimension(0)));
    let _ = app.update(Message::ArmDimensionReference(Some((view.clone(), 0))));
    // 100 pixels to the metre, y down; the dimension line 20 pixels off
    let px = |q: [f64; 2]| Some(iced::Point::new(q[0] as f32 * 100.0, 500.0 - q[1] as f32 * 100.0));
    let click = |app: &mut App, at: [f64; 2]| {
        let d = app.document.view_marks(&plan).unwrap().0[0].clone();
        let hit = witness_at(&d, &px, 20.0, px(at).unwrap());
        if let Some(message) = witness_click(&view, 0, &d, hit, at) {
            let _ = app.update(message);
        }
    };
    let stations = |app: &App| app.document.view_marks(&plan).unwrap().0[0].references().map(|(q, _)| q[0]).collect::<Vec<_>>();
    // the last two witness lines stay
    click(&mut app, [4.0, 0.1]);
    assert_eq!(stations(&app), [0.0, 4.0]);
    click(&mut app, [1.0, 0.0]);
    click(&mut app, [2.5, 0.0]);
    assert_eq!(stations(&app), [0.0, 1.0, 2.5, 4.0]);
    // on a witness line, between the point and the dimension line: that one goes
    click(&mut app, [1.02, 0.1]);
    assert_eq!(stations(&app), [0.0, 2.5, 4.0]);
    app.undo_step();
    assert_eq!(stations(&app), [0.0, 1.0, 2.5, 4.0]);
    let _ = app.update(Message::ArmDimensionReference(Some((view.clone(), 0))));
    let _ = app.update(Message::Escape);
    assert!(app.reference_target.is_none());
    // and the line itself is moved without its witness points
    let _ = app.update(Message::ShiftDimensionLine(view.clone(), 0, [0.0, 0.5]));
    let d = &app.document.view_marks(&plan).unwrap().0[0];
    assert_eq!(d.measured_ends()[0][1], 0.5);
    assert_eq!(d.from, [0.0, 0.0]);
}

#[test]
fn a_plan_of_the_services_shows_what_hangs_over_its_cut() {
    use bim_core::{LinearDef, LinearRole, PointDef, PointRole, ProfileDef};
    use glam::DVec3;
    let mut app = model();
    app.modeller.in_modeller = true;
    app.document.add_level("Upper", 3.0).unwrap();
    let point = |app: &mut App, role, at: DVec3| app.add_element("P", None, Shape::Point(PointDef { at, rotation: 0.0, size: DVec3::new(0.6, 0.6, 0.08), opening: None, mirrored: false, role })).unwrap();
    let light = point(&mut app, PointRole::Light, DVec3::new(2.0, 2.0, 2.5));
    let above = point(&mut app, PointRole::Light, DVec3::new(6.0, 2.0, 5.5));
    let shelf = point(&mut app, PointRole::Object, DVec3::new(4.0, 2.0, 2.0));
    let duct = LinearDef { start: DVec3::new(0.0, 4.0, 2.6), end: DVec3::new(8.0, 4.0, 2.6), profile: ProfileDef::Circle { diameter: 0.2 }, roll: 0.0, role: LinearRole::Duct };
    let duct = app.add_element("D", None, Shape::Linear(duct)).unwrap();
    app.keep_model_history();
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Floor, "Plan"));
    let view = app.shown_view().unwrap().to_string();
    let seen = |app: &mut App, x: std::ops::Range<f32>, y: std::ops::Range<f32>| {
        app.cuts.clear();
        app.cut_view(&view);
        let cut = &app.cuts[&view];
        crate::drawing::drawn(cut).any(|s| s.iter().all(|p| x.contains(&p[0]) && y.contains(&p[1])))
    };
    let (at_light, at_above, at_shelf, at_duct) = ((1.5..2.5, 1.5..2.5), (5.5..6.5, 1.5..2.5), (3.5..4.5, 1.5..2.5), (-0.1..8.1, 3.8..4.2));
    let all = |app: &mut App| [&at_light, &at_above, &at_shelf, &at_duct].map(|(x, y)| seen(app, x.clone(), y.clone()));
    assert_eq!(all(&mut app), [false; 4], "a floor plan ends at its cut");
    let outlined = |app: &mut App, id: ElementId| {
        app.sel.clear();
        app.select_modelled(id);
        !app.selected_outlines(&view).is_empty()
    };
    assert!(!outlined(&mut app, light));
    app.document.set_view_drawing(&view, Some(crate::document::SERVICES_PLAN.into()));
    assert_eq!(all(&mut app), [true, false, false, true], "the light and the duct of this storey, not the shelf");
    assert_eq!([light, above, shelf, duct].map(|id| outlined(&mut app, id)), [true, false, false, true]);
    // chosen in the pane, the drawing that stands there is made anew, and by going back too
    let stands = |app: &App| crate::drawing::drawn(&app.cuts[&view]).any(|s| s.iter().all(|p| at_light.0.contains(&p[0]) && at_light.1.contains(&p[1])));
    app.document.set_view_drawing(&view, None);
    app.cuts.clear();
    app.cut_view(&view);
    app.settle_modelled();
    app.keep_model_history();
    let _ = app.update(Message::ViewKind(crate::document::SERVICES_PLAN.into()));
    assert_eq!(app.document.view_drawing(&view), Some(crate::document::SERVICES_PLAN));
    assert!(stands(&app), "the light is on the plan at once");
    let _ = app.update(Message::Undo);
    assert_ne!(app.document.view_drawing(&view), Some(crate::document::SERVICES_PLAN));
    assert!(!stands(&app), "and gone with the kind of drawing");
}

#[test]
fn a_floor_plan_draws_an_object_by_the_component_of_its_type() {
    use crate::app::kinds::library::objects::ObjectMessage;
    use bim_core::{PointDef, PointRole};
    use bim_library::object::ObjectGroup;
    use glam::DVec3;
    use suite_library::objects::ObjectsExt;
    let mut app = model();
    app.modeller.in_modeller = true;
    let ty = suite_library::objects::add(&mut app.library, ObjectGroup::HeatSource).unwrap();
    let shape = PointDef { at: DVec3::new(3.0, 2.0, 0.0), rotation: std::f64::consts::FRAC_PI_2, size: DVec3::new(0.6, 0.6, 0.8), opening: None, mirrored: false, role: PointRole::Boiler };
    let id = app.add_element("B", None, Shape::Point(shape)).unwrap();
    let mut element = app.modeller.model.get(id).unwrap().clone();
    element.object_type = Some(ty.clone());
    app.modeller.model.replace(element).unwrap();
    app.keep_model_history();
    app.show_modelled();
    let level = app.document.levels()[0].path.clone();
    let _ = app.update(Message::NewPlanOf(level.as_str().into(), crate::document::PlanKind::Floor, "Plan"));
    let view = app.shown_view().unwrap().to_string();
    let cut = |app: &mut App| {
        app.cuts.clear();
        app.cut_view(&view);
        crate::drawing::drawn(&app.cuts[&view]).any(|s| s.iter().all(|p| (2.0..4.0).contains(&p[0]) && (1.0..3.0).contains(&p[1])))
    };
    assert!(cut(&mut app) && app.document.view_symbols(&view).is_empty(), "by its own shape");
    // the type is given a component: that is drawn, at its own size on the middle of the object
    let component = "gen-betonanker-m10";
    app.object_view.picked = Some(ty.clone());
    app.object_update(ObjectMessage::Pictured(Some(component.into())));
    let lines = app.document.view_symbols(&view).to_vec();
    assert!(!lines.is_empty() && !cut(&mut app), "by the component alone");
    let range = |axis: usize| lines.iter().flatten().map(|q| q[axis]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let ((x0, x1), (y0, y1)) = (range(0), range(1));
    assert!(((x0 + x1) / 2.0 - 3.0).abs() < 1e-6 && ((y0 + y1) / 2.0 - 2.0).abs() < 1e-6, "{x0} {x1} {y0} {y1}");
    let piece = crate::document::component_outline(component).unwrap();
    let wide = |axis: usize| piece.lines.iter().flatten().map(|q| q[axis]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    assert!((x1 - x0 - (wide(1).1 - wide(1).0)).abs() < 1e-6, "a quarter turned with the object");
    // at a level of detail with a component of its own that one is drawn, at the others as before
    use bim_library::detail::Detail;
    use crate::drawing::view_look::Field;
    let sign = "sign-toilet-wc";
    app.object_update(ObjectMessage::PlanLevel(Some(Detail::D200)));
    app.object_update(ObjectMessage::Pictured(Some(sign.into())));
    assert_eq!(app.document.view_symbols(&view), lines, "the view shows LOD 350");
    let _ = app.update(Message::ViewLook(view.as_str().into(), Field::Detail, "outline".into()));
    let at_200 = app.document.view_symbols(&view).to_vec();
    assert_eq!(at_200.len(), crate::document::component_outline(sign).unwrap().lines.len());
    let class_of = app.modeller.model.get(id).unwrap().class();
    let _ = app.update(Message::ViewLook(view.as_str().into(), Field::Class(class_of.into(), crate::drawing::view_look::ClassPart::Detail), "layers".into()));
    assert_eq!(app.document.view_symbols(&view), lines, "the class at a level of its own");
    let _ = app.update(Message::ViewLook(view.as_str().into(), Field::Class(class_of.into(), crate::drawing::view_look::ClassPart::Detail), "".into()));
    assert_eq!(app.document.view_symbols(&view), at_200);
    // the level of the project, for a view that says none
    let _ = app.update(Message::ViewLook(view.as_str().into(), Field::Detail, "".into()));
    assert_eq!(app.document.view_symbols(&view), lines);
    let _ = app.update(Message::Material(crate::app::kinds::library::materials::MaterialMessage::Detail(Detail::D200)));
    assert_eq!(app.document.view_symbols(&view), at_200);
    // it is in the file of the library, and taken away for that level the one of every level is back
    let kept = serde_json::to_value(app.library.object_type(&ty).unwrap()).unwrap();
    assert_eq!((&kept["plan_at"]["200"], serde_json::from_value::<bim_library::object::ObjectType>(kept.clone()).unwrap().plan_component_at(Detail::D200)), (&serde_json::json!(sign), Some(sign)));
    app.object_update(ObjectMessage::Pictured(None));
    assert_eq!(app.document.view_symbols(&view), lines);
    app.object_update(ObjectMessage::PlanLevel(None));
    // a view can draw it as it stands, and a type without a component does so again
    let class = app.modeller.model.get(id).unwrap().class();
    assert_eq!(app.usually_drawn(&view, class), Some(crate::drawing::view_look::Drawn::Symbol));
    app.object_update(ObjectMessage::Pictured(None));
    assert!(cut(&mut app) && app.document.view_symbols(&view).is_empty());
}
