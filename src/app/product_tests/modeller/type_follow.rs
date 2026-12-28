#![allow(dead_code)]
use suite_modeller::*;
use suite_modeller::type_follow::*;
use crate::app::App;
use bim_core::{BuildUpDef, ElementId, LinearDef, ProfileDef, Refusal, Shape};
use bim_library::{Lang, Library, LinearRole};
use openaec_ui::Language;

use crate::app::buildups::BuildUpMessage;

use crate::app::materials::MaterialMessage;

use crate::app::profiles::ProfileMessage;

use crate::app::systems::{Part, Size, SystemMessage};

use crate::app::Message;


use bim_core::element::PlanarForm;

use bim_core::{PlanarDef, SystemDef};

use bim_library::HatchKind;

use glam::{DVec2, DVec3};

pub fn wall(app: &App, x: f64, build_up: &str) -> Shape {
    let form = PlanarForm::Wall { start: DVec2::new(x, 0.0), end: DVec2::new(x, 4.0), base: 0.0, height: 3.0 };
    Shape::Planar(PlanarDef { form, thickness: 0.1, openings: Vec::new(), build_up: None }.with_build_up(BuildUpDef::from_library(&app.library, build_up)))
}

pub fn column(app: &App, x: f64, id: &str) -> Shape {
    let profile = linear_profile(&app.library, id).expect("a linear type of the library");
    Shape::Linear(LinearDef { start: DVec3::new(x, 10.0, 0.0), end: DVec3::new(x, 10.0, 3.0), profile, roll: 0.0, role: Default::default() })
}

pub fn thickness(app: &App, id: ElementId) -> f64 {
    match &app.modeller.model.get(id).unwrap().shape {
        Shape::Planar(p) => p.total_thickness(),
        _ => panic!("no wall"),
    }
}

pub fn profile(app: &App, id: ElementId) -> ProfileDef {
    match &app.modeller.model.get(id).unwrap().shape {
        Shape::Linear(l) => l.profile.clone(),
        _ => panic!("no column"),
    }
}

/// An app with a project of its own to model in.
pub fn project() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    app
}

#[test]
fn walls_and_slabs_follow_their_build_up() {
    let mut app = project();
    let concrete = app.library.buildups.iter().find(|b| b.layers.len() == 1 && b.layers[0].material == "concrete" && b.role == bim_library::Role::Wall).expect("a concrete wall").id.clone();
    let other = app.library.buildups.iter().find(|b| b.id != concrete && b.role == bim_library::Role::Wall).unwrap().id.clone();
    let a = app.add_element("Wall", None, wall(&app, 0.0, &concrete)).unwrap();
    let b = app.add_element("Wall", None, wall(&app, 2.0, &concrete)).unwrap();
    let c = app.add_element("Wall", None, wall(&app, 4.0, &other)).unwrap();
    let before = (thickness(&app, a), thickness(&app, c));
    assert_eq!(app.type_use(TypeRef::BuildUp(&concrete)), Use { elements: vec![a, b], stale: Vec::new() });
    // the type gets thicker: its walls do, the other type's wall does not
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(concrete.clone())));
    let _ = app.update(Message::BuildUp(BuildUpMessage::Typed(0, "275".into())));
    let _ = app.update(Message::BuildUp(BuildUpMessage::Done));
    assert_eq!((thickness(&app, a), thickness(&app, b), thickness(&app, c)), (0.275, 0.275, before.1));
    assert_eq!(app.type_use(TypeRef::BuildUp(&concrete)), Use { elements: vec![a, b], stale: Vec::new() });
    // a layer more: the walls have it too
    let _ = app.update(Message::BuildUp(BuildUpMessage::AddLayer(0)));
    assert_eq!(thickness(&app, a), 0.55);
    // the change of the type and of its walls is one step: taken back, the type has one
    // layer again and so have its walls; made again, both have two
    assert!(app.can_undo());
    let _ = app.update(Message::Undo);
    assert_eq!((thickness(&app, a), app.library.buildup(&concrete).unwrap().layers.len()), (0.275, 1));
    assert!(app.type_use(TypeRef::BuildUp(&concrete)).stale.is_empty());
    let _ = app.update(Message::Redo);
    assert_eq!((thickness(&app, a), app.library.buildup(&concrete).unwrap().layers.len()), (0.55, 2));
    // a type changed without its elements (as in a file whose elements are older than
    // their type): the walls are told to be behind it, and are made as it is when asked
    crate::app::buildups::change(&mut app.library, &concrete, |b| b.layers[0].thickness = 0.3).unwrap();
    assert_eq!(app.type_use(TypeRef::BuildUp(&concrete)).stale, vec![a, b]);
    let _ = app.update(Message::BuildUp(BuildUpMessage::Follow));
    assert!((thickness(&app, a) - 0.575).abs() < 1e-12 && app.type_use(TypeRef::BuildUp(&concrete)).stale.is_empty());
    // a name of its own changes no element: its step shares the elements of the one before
    let base = app.modeller.base.model.clone();
    let _ = app.update(Message::BuildUp(BuildUpMessage::Named("Kernwand".into())));
    assert!(std::sync::Arc::ptr_eq(&base, &app.modeller.base.model));
    // and an element placed changes no type: its step shares the library, the standard, the
    // house style and the levels of the one before
    let base = app.modeller.base.clone();
    app.add_element("Wall", None, wall(&app, 9.0, &concrete)).unwrap();
    app.keep_model_history();
    let now = &app.modeller.base;
    assert_ne!(now.model, base.model);
    let shares = |a: bool, what: &str| assert!(a, "{what} copied");
    shares(std::sync::Arc::ptr_eq(now.library.as_ref().unwrap(), base.library.as_ref().unwrap()), "library");
    shares(std::sync::Arc::ptr_eq(now.standard.as_ref().unwrap(), base.standard.as_ref().unwrap()), "standard");
    shares(std::sync::Arc::ptr_eq(now.house.as_ref().unwrap(), base.house.as_ref().unwrap()), "house style");
    shares(std::sync::Arc::ptr_eq(&now.levels, &base.levels), "levels");
}

#[test]
fn a_material_hatched_as_air_is_a_cavity_in_the_walls_made_of_it() {
    let mut app = project();
    let cavity_wall = app.library.buildups.iter().find(|b| b.layers.iter().any(|layer| layer.material == "air")).expect("a cavity wall").id.clone();
    let a = app.add_element("Wall", None, wall(&app, 0.0, &cavity_wall)).unwrap();
    let cavities = |app: &App| match &app.modeller.model.get(a).unwrap().shape {
        Shape::Planar(p) => p.build_up.as_ref().unwrap().layers.iter().filter(|layer| layer.cavity).count(),
        _ => 0,
    };
    assert_eq!(cavities(&app), 1);
    // the cavity's material drawn as insulation: it is a solid layer of the wall
    let _ = app.update(Message::Material(MaterialMessage::Pick("air".into())));
    let _ = app.update(Message::Material(MaterialMessage::Hatch(HatchKind::Insulation)));
    assert_eq!((cavities(&app), app.type_use(TypeRef::BuildUp(&cavity_wall)).stale), (0, Vec::new()));
    let _ = app.update(Message::Material(MaterialMessage::Hatch(HatchKind::Air)));
    assert_eq!(cavities(&app), 1);
}

#[test]
fn a_wall_of_one_material_is_cut_with_that_materials_own_hatch() {
    let mut app = project();
    let timber = app.library.buildups.iter().find(|b| b.layers.len() == 1 && b.layers[0].material == "timber" && b.role == bim_library::Role::Wall).expect("a timber wall").id.clone();
    let a = app.add_element("Wall", None, wall(&app, 0.0, &timber)).unwrap();
    let pattern = |app: &App| {
        let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).expect("the model shows").model.clone();
        let layer = shown.layers.iter().position(|l| l.elements.iter().any(|e| e.0 == a.0)).expect("the wall's layer");
        crate::hatching::pattern_of(&shown, layer, Some(a.0), bim_library::DrawingStandard::Nen47)
    };
    // timber starts with the softwood sign: lines at 45°, 1.5 mm of the tile apart at 0.75
    let softwood = pattern(&app);
    assert_eq!((softwood.grids.len(), softwood.fill), (1, Some([230, 190, 155])));
    assert!((softwood.grids[0].offset - 1.5 * 0.75 * 0.05).abs() < 1e-12);
    // given the hardwood sign it is crossed; without a hatch of its own, its hatch kind
    let _ = app.update(Message::Material(MaterialMessage::Pick("timber".into())));
    let _ = app.update(Message::Material(MaterialMessage::Sign(Some("openaec-13".into()))));
    assert_eq!(pattern(&app).grids.len(), 2);
    let _ = app.update(Message::Material(MaterialMessage::Sign(None)));
    assert_eq!(pattern(&app), bim_library::HatchKind::Timber.pattern(bim_library::DrawingStandard::Nen47).into());
}

#[test]
fn an_element_has_the_nl_sfb_code_of_its_type() {
    let mut app = project();
    let a = app.add_element("Wall", None, wall(&app, 0.0, "wall.cavity-pir-360")).unwrap();
    let b = app.add_element("Wall", None, wall(&app, 3.0, "wall.metal-stud-75")).unwrap();
    let code = |app: &App, id: ElementId| {
        let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
        shown.element_props(id.0).into_iter().find(|(k, _)| k == "NL-SfB").map(|(_, v)| v)
    };
    assert_eq!((code(&app, a).as_deref(), code(&app, b).as_deref()), (Some("21"), Some("21")));
    // the partition's type is given the code of an internal wall: its elements have it
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick("wall.metal-stud-75".into())));
    let _ = app.update(Message::BuildUp(BuildUpMessage::Coded(Some("22".into()))));
    assert_eq!((code(&app, a).as_deref(), code(&app, b).as_deref()), (Some("21"), Some("22")));
    // and the file has it as IFCX has a classification
    let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).unwrap().model.clone();
    let mut out = Vec::new();
    crate::export::ifcx::write(&shown, &app.document, "codes.ifcx", &mut out).unwrap();
    let text = serde_json::to_string(&serde_json::from_slice::<serde_json::Value>(&out).unwrap()).unwrap();
    assert!(text.contains(r#""nlsfb::class":{"code":"22","uri":"https://identifier.buildingsmart.org/uri/nlsfb/nlsfb2005/2.2/class/22"}"#), "the partition's node has its code");
    assert!(!text.contains("bsi::ifc::prop::NL-SfB"));
}

#[test]
fn an_element_says_what_its_type_says_for_a_delivery_and_the_file_has_it_in_ifcs_own_sets() {
    let mut app = project();
    let id = "wall.cavity-pir-360";
    let a = app.add_element("Wall", None, wall(&app, 0.0, id)).unwrap();
    let shown = |app: &App| app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
    let said = |app: &App, key: &str| shown(app).element_props(a.0).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    // an external wall by its code; a fire rating nobody filled in is not made up
    assert_eq!((said(&app, "IsExternal").as_deref(), said(&app, "FireRating")), (Some("true"), None));
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(id.into())));
    let _ = app.update(Message::BuildUp(BuildUpMessage::FireRating("60".into())));
    assert_eq!(said(&app, "FireRating").as_deref(), Some("60"));
    // whether it bears once its type says so, and the mark of its type as the reference
    assert_eq!((said(&app, "LoadBearing"), said(&app, "Reference")), (None, None));
    app.library.buildups.iter_mut().find(|b| b.id == id).unwrap().delivery.load_bearing = Some(false);
    app.library.set_mark(&bim_library::link::LinkKind::BuildUp.path(id), " W-01 ").unwrap();
    // the strength classes of its layers, each once
    let layer = app.library.buildup(id).unwrap().layers[0].material.clone();
    app.library.materials.iter_mut().find(|m| m.key == layer).unwrap().grade = Some("C20/25".into());
    app.show_modelled();
    assert_eq!(said(&app, "Grade").map(|g| g.matches("C20/25").count()), Some(1));
    let mut out = Vec::new();
    crate::export::ifc::write(&shown(&app), &app.document, "delivery.ifc", &mut out).unwrap();
    let step = String::from_utf8(out).unwrap();
    assert_eq!((said(&app, "LoadBearing").as_deref(), said(&app, "Reference").as_deref()), (Some("false"), Some("W-01")));
    for line in ["'LoadBearing',$,IFCBOOLEAN(.F.),$", "'Reference',$,IFCIDENTIFIER('W-01'),$", "'IsExternal',$,IFCBOOLEAN(.T.),$", "'FireRating',$,IFCLABEL('60'),$", "'Pset_WallCommon'", "'Pset_MaterialConcrete'"] {
        assert!(step.contains(line), "{line}");
    }
    assert_eq!(step.matches("'IsExternal'").count(), 1, "not twice");
}

#[test]
fn an_element_says_the_property_sets_of_its_type_and_an_ifc_file_has_them_on_the_type() {
    use bim_library::link::LinkKind;
    use suite_library::sets::{Field, SetsMessage};
    let mut app = project();
    let id = "wall.cavity-pir-360";
    let (a, b) = (app.add_element("Wall", None, wall(&app, 0.0, id)).unwrap(), app.add_element("Wall", None, wall(&app, 6.0, id)).unwrap());
    let post = app.library.linear_types_of(LinearRole::Column).next().expect("a column type").id.clone();
    let c = app.add_element("Column", None, column(&app, 12.0, &post)).unwrap();
    for (item, set, rows) in [(LinkKind::BuildUp.path(id), "Office", [("Number", "W-12"), ("Reusable", "true")]), (LinkKind::Linear.path(&post), "Office", [("Number", "C-3"), ("", "")])] {
        let _ = app.update(Message::Sets(SetsMessage::AddSet(item.clone())));
        let _ = app.update(Message::Sets(SetsMessage::AddProperty(item.clone(), 0)));
        let _ = app.update(Message::Sets(SetsMessage::Typed(item.clone(), Field::Set(0), set.into())));
        for (k, (name, value)) in rows.into_iter().enumerate() {
            let _ = app.update(Message::Sets(SetsMessage::Typed(item.clone(), Field::Property(0, k), name.into())));
            let _ = app.update(Message::Sets(SetsMessage::Typed(item.clone(), Field::Value(0, k), value.into())));
        }
    }
    let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
    let said = |e: ElementId, key: &str| shown.element_props(e.0).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    assert_eq!((said(a, "Office.Number").as_deref(), said(b, "Office.Reusable").as_deref(), said(c, "Office.Number").as_deref(), said(c, "Office.Reusable")), (Some("W-12"), Some("true"), Some("C-3"), None));
    let mut out = Vec::new();
    crate::export::ifc::write(&shown, &app.document, "sets.ifc", &mut out).unwrap();
    let step = String::from_utf8(out).unwrap();
    // a set per type, whatever the elements of it, and none of it on the elements themselves
    let sets: Vec<&str> = step.lines().filter(|line| line.contains("=IFCPROPERTYSET(") && line.contains(",'Office',")).collect();
    assert_eq!(sets.len(), 2, "{sets:?}");
    for class in ["=IFCWALLTYPE(", "=IFCCOLUMNTYPE("] {
        let types: Vec<&str> = step.lines().filter(|line| line.contains(class)).collect();
        assert_eq!(types.len(), 1, "{types:?}");
        assert!(sets.iter().any(|set| types[0].contains(&format!("({})", set.split('=').next().unwrap()))), "{} has one of {sets:?}", types[0]);
    }
    for entity in sets.iter().map(|set| set.split('=').next().unwrap()) {
        assert!(!step.lines().any(|line| line.contains("=IFCRELDEFINESBYPROPERTIES(") && line.ends_with(&format!(",{entity});"))), "{entity} is of no element");
    }
    assert!(step.contains("'Reusable',$,IFCBOOLEAN(.T.),$") && step.contains("'Number',$,IFCLABEL('W-12'),$") && !step.contains("'Office.Number'"));
}

#[test]
fn an_ifc_file_has_the_mark_of_a_type_as_its_tag() {
    use bim_library::link::LinkKind;
    use suite_library::sets::{Field, SetsMessage};
    let mut app = project();
    let post = app.library.linear_types_of(LinearRole::Column).next().expect("a column type").id.clone();
    let _ = app.add_element("Wall", None, wall(&app, 0.0, "wall.cavity-pir-360")).unwrap();
    let _ = app.add_element("Wall", None, wall(&app, 6.0, "wall.metal-stud-75")).unwrap();
    let _ = app.add_element("Column", None, column(&app, 12.0, &post)).unwrap();
    let types = |app: &App| -> Vec<String> {
        let shown = app.modeller.shown.and_then(|at| app.models.iter().find(|e| e.model.id == at)).expect("the model shows").model.clone();
        let mut out = Vec::new();
        crate::export::ifc::write(&shown, &app.document, "marks.ifc", &mut out).unwrap();
        String::from_utf8(out).unwrap().lines().filter(|line| line.contains("=IFCWALLTYPE(") || line.contains("=IFCCOLUMNTYPE(")).map(str::to_string).collect()
    };
    let before = types(&app);
    assert_eq!(before.len(), 3, "{before:?}");
    for (item, mark) in [(LinkKind::BuildUp.path("wall.cavity-pir-360"), " W-01 "), (LinkKind::Linear.path(&post), "K-02")] {
        let _ = app.update(Message::Sets(SetsMessage::Typed(item, Field::Mark, mark.into())));
    }
    // after its name: no description, no occurrence, no property sets, no shape, then the tag;
    // the type without a mark has none, and each keeps the GlobalId it had
    let after = types(&app);
    let tagged = |class: &str, mark: &str| after.iter().filter(|line| line.contains(class) && line.contains(&format!("',$,$,$,$,'{mark}',$,"))).count();
    assert_eq!((tagged("=IFCWALLTYPE(", "W-01"), tagged("=IFCCOLUMNTYPE(", "K-02")), (1, 1), "{after:?}");
    // (the number of a line says nothing: what is written before it moves it)
    let said = |line: &String| line.split_once('=').map(|(_, said)| said.to_string());
    assert_eq!(after.iter().filter(|line| before.iter().any(|b| said(b) == said(line))).count(), 1, "{after:?}");
    let guid = |line: &String| line.split('\'').nth(1).map(str::to_string);
    assert_eq!(after.iter().map(guid).collect::<Vec<_>>(), before.iter().map(guid).collect::<Vec<_>>());
}

#[test]
fn systems_follow_their_type() {
    let mut app = project();
    let line = |y: f64| SystemDef { start: DVec2::new(0.0, y), end: DVec2::new(6.0, y), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
    let frame = app.add_element("Frame", None, Shape::System(line(0.0).typed_from(&app.library, "system.timber-frame-140").unwrap())).unwrap();
    let masonry = app.add_element("Masonry", None, Shape::System(line(8.0).typed_from(&app.library, "system.masonry-waal-stretcher").unwrap())).unwrap();
    let untyped = app.add_element("Curtain wall", None, Shape::System(line(16.0))).unwrap();
    let system = |app: &App, id: ElementId| match &app.modeller.model.get(id).unwrap().shape {
        Shape::System(s) => s.clone(),
        _ => panic!("no system"),
    };
    assert_eq!(app.type_use(TypeRef::System("system.timber-frame-140")), Use { elements: vec![frame], stale: Vec::new() });
    // studs and insulation of 184: the frame has them, with its layers moved out; the
    // others are as they were
    let (other, plain) = (system(&app, masonry), system(&app, untyped));
    let _ = app.update(Message::SystemType(SystemMessage::Pick("system.timber-frame-140".into())));
    for size in [Size::Depth, Size::Thickness] {
        let _ = app.update(Message::SystemType(SystemMessage::Typed(Part::Face, size, "184".into())));
        let _ = app.update(Message::SystemType(SystemMessage::Done));
    }
    let now = system(&app, frame);
    let t = app.library.system_type("system.timber-frame-140").unwrap();
    assert_eq!((now.member.y, now.panel, &now.system_type.as_ref().unwrap().layers), (0.184, 0.184, &t.layers));
    assert!((t.layers[0].offset - 0.09225).abs() < 1e-12, "the membrane lies against the deeper frame");
    assert_eq!((system(&app, masonry), system(&app, untyped)), (other, plain));
    assert!(app.type_use(TypeRef::System("system.timber-frame-140")).stale.is_empty() && app.follow_refused.is_empty());
    // a layer away: the frame loses it; taken back, the type and the frame have it again
    let _ = app.update(Message::SystemType(SystemMessage::RemoveLayer(0)));
    assert_eq!(system(&app, frame).system_type.unwrap().layers.len(), 4);
    let _ = app.update(Message::Undo);
    assert_eq!((system(&app, frame).system_type.unwrap().layers.len(), app.library.system_type("system.timber-frame-140").unwrap().layers.len()), (5, 5));
    assert!(app.type_use(TypeRef::System("system.timber-frame-140")).stale.is_empty());
    // a type changed without its elements: the frame is behind it until asked
    crate::app::systems::change(&mut app.library, "system.timber-frame-140", |t| {
        t.layers.remove(0);
    })
    .unwrap();
    assert_eq!(app.type_use(TypeRef::System("system.timber-frame-140")).stale, vec![frame]);
    let _ = app.update(Message::SystemType(SystemMessage::Follow));
    assert_eq!(system(&app, frame).system_type.unwrap().layers.len(), 4);
}

#[test]
fn columns_and_beams_follow_their_linear_type_by_its_name() {
    let mut app = project();
    let types: Vec<String> = app.library.linear_types_of(LinearRole::Column).map(|t| t.id.clone()).collect();
    let (first, second) = (types[0].clone(), types[1].clone());
    let a = app.add_element("Column", None, column(&app, 0.0, &first)).unwrap();
    let b = app.add_element("Column", None, column(&app, 2.0, &second)).unwrap();
    // a beam named as the column type is no column of it
    let lying = match column(&app, 0.0, &first) {
        Shape::Linear(l) => Shape::Linear(LinearDef { start: DVec3::new(0.0, 20.0, 3.0), end: DVec3::new(4.0, 20.0, 3.0), ..l }),
        shape => shape,
    };
    let beam = app.add_element("Beam", None, lying).unwrap();
    assert_eq!(app.type_use(TypeRef::Linear(&first)), Use { elements: vec![a], stale: Vec::new() });
    let (other, beam_before) = (profile(&app, b), profile(&app, beam));
    // its profile changes: its name does, and the column takes both
    let _ = app.update(Message::Profile(ProfileMessage::Pick(first.clone())));
    let _ = app.update(Message::Profile(ProfileMessage::Typed(0, "450".into())));
    let _ = app.update(Message::Profile(ProfileMessage::Done));
    let name = app.library.linear_name(&first, Lang::En).unwrap();
    let t = app.library.linear_type(&first).unwrap().clone();
    assert_eq!(profile(&app, a), ProfileDef::Catalogue { designation: name.clone(), shape: t.profile.clone() });
    assert_ne!(Some(&name), linear_links(&Library::starter()).iter().find(|link| link.id == first).map(|link| &link.name), "the name follows the profile");
    assert_eq!((profile(&app, b), profile(&app, beam)), (other, beam_before));
    assert_eq!(app.type_use(TypeRef::Linear(&first)), Use { elements: vec![a], stale: Vec::new() });
    // a name typed for it: the column is named so too, and stays of its type
    let _ = app.update(Message::Profile(ProfileMessage::Named("K1".into())));
    assert_eq!(profile(&app, a), ProfileDef::Catalogue { designation: "K1".into(), shape: t.profile.clone() });
    assert_eq!(app.type_use(TypeRef::Linear(&first)).elements, vec![a]);
    // a profile of the steel table: the column is of steel's HEB 300
    let _ = app.update(Message::Profile(ProfileMessage::Named(String::new())));
    let _ = app.update(Message::Profile(ProfileMessage::Steel("HEB 300".into())));
    assert_eq!(Some(profile(&app, a)), ProfileDef::steel("HEB 300"));
    // taken back, the type is of concrete again and so is its column
    let _ = app.update(Message::Undo);
    assert_eq!(profile(&app, a), ProfileDef::Catalogue { designation: name.clone(), shape: t.profile.clone() });
    assert_eq!(app.type_use(TypeRef::Linear(&first)), Use { elements: vec![a], stale: Vec::new() });
}

#[test]
fn a_column_of_a_concrete_type_is_of_concrete_and_looks_so() {
    let mut app = project();
    let concrete = app.library.linear_types_of(LinearRole::Column).find(|t| t.material == "concrete").unwrap().id.clone();
    let id = app.add_element("Column", None, column(&app, 0.0, &concrete)).unwrap();
    let shown = app.modeller.kept.shown[&id].clone().expect("a column shows");
    let grey = app.library.material("concrete").unwrap().colour;
    assert_eq!(shown[0].colours[0][..3], grey[..3]);
    assert!(shown[0].props.contains("\"Material\":\"concrete\""), "{}", shown[0].props);
    // one of no type looks so once there are bars in it
    let shape = |x: f64| Shape::Linear(LinearDef { role: Default::default(), start: DVec3::new(x, 5.0, 0.0), end: DVec3::new(x, 5.0, 3.0), profile: ProfileDef::Rectangle { width: 0.31, height: 0.31 }, roll: 0.0 });
    let id = app.add_element("Column", None, shape(4.0)).unwrap();
    let colour = |app: &App| app.modeller.kept.shown[&id].as_ref().unwrap()[0].colours[0];
    assert_ne!(colour(&app)[..3], grey[..3]);
    app.select_modelled(id);
    let _ = app.update(Message::Reinforce(true));
    assert!(app.modeller.model.get(id).unwrap().reinforcement.is_some());
    assert_eq!(colour(&app)[..3], grey[..3]);
}

#[test]
fn typing_at_a_linear_type_makes_only_its_own_members_again() {
    let mut app = project();
    let types: Vec<String> = app.library.linear_types_of(LinearRole::Column).map(|t| t.id.clone()).collect();
    let a = app.add_element("Column", None, column(&app, 0.0, &types[0])).unwrap();
    let b = app.add_element("Column", None, column(&app, 20.0, &types[1])).unwrap();
    let shown = |app: &App, id: ElementId| app.modeller.kept.shown[&id].clone().expect("a column shows");
    let _ = app.update(Message::Profile(ProfileMessage::Pick(types[0].clone())));
    // a name, a profile and a code: the column of the type each time, the other never
    for message in [ProfileMessage::Named("K1".into()), ProfileMessage::Coded(Some("28.99".into()))] {
        let (own, other) = (shown(&app, a), shown(&app, b));
        let _ = app.update(Message::Profile(message));
        assert!(!std::sync::Arc::ptr_eq(&own, &shown(&app, a)));
        assert!(std::sync::Arc::ptr_eq(&other, &shown(&app, b)), "a column of another type is kept");
    }
    // (and all of it is as when it is all made again: `show_modelled` compares that in a test)
    assert!(shown(&app, a)[0].props.contains("28.99"), "{}", shown(&app, a)[0].props);
}

#[test]
fn an_element_the_kernel_refuses_stays_as_it_was_and_is_told_of() {
    let mut app = project();
    let cavity_wall = app.library.buildups.iter().find(|b| b.layers.iter().any(|layer| layer.material == "air")).expect("a cavity wall").id.clone();
    let a = app.add_element("Wall", None, wall(&app, 0.0, &cavity_wall)).unwrap();
    let solid = |app: &App| match &app.modeller.model.get(a).unwrap().shape {
        Shape::Planar(p) => p.build_up.as_ref().unwrap().layers.iter().filter(|layer| !layer.cavity).count(),
        _ => 0,
    };
    // every layer a cavity: a type the library holds, and no wall the kernel makes; the
    // wall follows until its last solid layer would go, and keeps that one
    let layers = app.library.buildup(&cavity_wall).unwrap().layers.len();
    let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(cavity_wall.clone())));
    for layer in 0..layers {
        let _ = app.update(Message::BuildUp(BuildUpMessage::Material(layer, "air".into())));
    }
    assert!(app.library.buildup(&cavity_wall).unwrap().layers.iter().all(|layer| layer.material == "air"));
    assert_eq!(solid(&app), 1);
    assert_eq!(app.follow_refused, vec![(a, Refusal::NoLayers)]);
    assert_eq!(app.type_use(TypeRef::BuildUp(&cavity_wall)), Use { elements: vec![a], stale: vec![a] });
    // the pane says so, with the way to try again
    let l = Language::English;
    let used = app.type_use(TypeRef::BuildUp(&cavity_wall));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 200.0), use_note(app.theme.palette(), l, &used, &app.follow_refused, Message::BuildUp(BuildUpMessage::Follow)));
    assert!(pane.find("Elements of this type in the model: 1. They follow a change of the type.").is_ok());
    assert!(pane.find("Not as the type is now: 1").is_ok() && pane.find("Update").is_ok());
    assert!(pane.find(format!("Not updated: 1 ({})", Refusal::NoLayers.reason()).as_str()).is_ok());
}
