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
