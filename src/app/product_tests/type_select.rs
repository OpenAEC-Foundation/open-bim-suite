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
fn a_picked_text_has_the_selector_too_with_the_reason_it_has_no_types_yet() {
    let (mut app, _) = plan_with_marks();
    app.mark_pick = Some(crate::app::marks::MarkPick::Note(0));
    let choices = app.type_choices(Language::English).expect("every selection has the selector");
    assert!(choices.off.is_some() && choices.options.is_empty(), "{choices:?}");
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
