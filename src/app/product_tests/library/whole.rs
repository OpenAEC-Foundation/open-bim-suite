//! What holds for every kind of thing of the library at once: that it is as it was after a save,
//! that a copy is its own, that a search finds it, that each edit is a step to take back.

use crate::app::ext::*;
use crate::app::undo::Typing;
use crate::app::{App, Message};
use bim_library::connection::ConnectionType;
use bim_library::ifcx::{buildup_path, material_path};
use bim_library::link::LinkKind;
use bim_library::object::ObjectGroup;
use bim_library::{HatchKind, Lang, Library};
use openaec_ui::Language;
use suite_library::buildups::BuildUpMessage;
use suite_library::codes::CodeMessage;
use suite_library::connections::{ConnectionMessage, Field as ConnectionField};
use suite_library::drawing_sets::DrawingSetMessage;
use suite_library::materials::MaterialMessage;
use suite_library::objects::{Field as ObjectField, ObjectMessage};
use suite_library::profiles::ProfileMessage;
use suite_library::services::{Field as ServiceField, ServiceMessage};
use suite_library::systems::SystemMessage;
use suite_library::view_templates::ViewTemplateMessage;
use suite_library::{Category, Item, LibrariesMessage, Shelf, Source};

/// The project of `app` saved as a file and opened in a new program.
fn opened(app: &App) -> App {
    let model = app.model.clone().expect("a model");
    let bytes = crate::export::to_bytes(&model, &app.document_now(), "library.ifcx").expect("IFCX");
    let source = crate::loaders::Source::Bytes { name: "library.ifcx".into(), data: std::sync::Arc::new(bytes) };
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back")));
    back
}

/// An app in a new model with one wall.
fn modelled() -> App {
    let mut app = App::default();
    app.new_model("Level 0");
    let shape = app.shape_for(crate::app::kinds::modeller::base::ModelTool::Wall, glam::DVec3::ZERO, glam::DVec3::new(4.0, 0.0, 0.0));
    app.add_element("Wall", None, shape).expect("a wall");
    app.keep_model_history();
    app
}

#[test]
fn the_library_of_a_project_is_as_it_was_saved_after_it_is_opened() {
    let mut app = modelled();
    // a material every project starts with, in another colour and with other hatches
    assert!(app.library.choose_hatch_standard("nen47"));
    let brick = app.library.materials.iter_mut().find(|m| m.key == "brick").expect("brick");
    brick.colour = [1, 2, 3];
    brick.hatch = HatchKind::Generic;
    // an object every project starts with, larger and no longer linked; one of its own; a
    // favourite connection
    let id = app.library.object_types[0].id.clone();
    app.library.break_link(&id);
    app.library.object_types[0].size[0] += 0.123;
    let own = suite_library::objects::add(&mut app.library, ObjectGroup::Luminaire).expect("an object");
    app.library.connection_types[3].favourite = true;
    app.library.detail = Some(bim_library::detail::Detail::D500);
    app.show_modelled();
    let back = opened(&app);
    assert_eq!(back.library.material("brick"), app.library.material("brick"));
    assert_eq!(back.library.hatch_standard().map(|s| s.key.as_str()), Some("nen47"));
    assert_eq!((back.library.object_type(&id), back.library.object_type(&own)), (app.library.object_type(&id), app.library.object_type(&own)));
    assert_eq!((back.library.detail, back.library.connection_types[3].favourite), (app.library.detail, true));
    // nothing came twice, and everything is where it was
    for kind in LinkKind::ALL {
        let ids = |app: &App| app.library.ids(kind).into_iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!((ids(&back), back.library.ids(kind).len()), (ids(&app), app.library.ids(kind).len()), "{kind:?}");
    }
    assert!(!back.can_undo(), "opening a project is no step");
}

#[test]
fn an_opened_project_says_how_large_its_file_is_also_after_a_change() {
    let mut back = opened(&modelled());
    let said = |app: &App| app.model.as_ref().map(|m| (m.file_size.get(), m.load_time));
    let (size, time) = said(&back).expect("a model");
    assert!(size > 0 && !time.is_zero(), "{size} {time:?}");
    let shape = back.shape_for(crate::app::kinds::modeller::base::ModelTool::Wall, glam::DVec3::Y, glam::DVec3::new(4.0, 1.0, 0.0));
    back.add_element("Wall", None, shape).expect("a wall");
    back.show_modelled();
    assert_eq!(said(&back), Some((size, time)));
}

#[test]
fn a_file_that_is_saved_says_its_new_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("house.ifcx");
    let mut app = App::default();
    let source = modelled();
    std::fs::write(&path, crate::export::to_bytes(source.model.as_ref().unwrap(), &source.document_now(), "house.ifcx").unwrap()).unwrap();
    app.set_model(std::sync::Arc::new(crate::loaders::load(&path).unwrap()));
    let there = || std::fs::metadata(&path).unwrap().len();
    let said = |app: &App| (app.model.as_ref().unwrap().file_size.get(), app.models[0].model.file_size.get());
    assert_eq!(said(&app), (there(), there()));
    // the model grows, and is saved over the file
    for k in 0..5 {
        let y = f64::from(k) + 1.0;
        let shape = app.shape_for(crate::app::kinds::modeller::base::ModelTool::Wall, glam::DVec3::new(0.0, y, 0.0), glam::DVec3::new(4.0, y, 0.0));
        app.add_element("Wall", None, shape).expect("a wall");
    }
    app.show_modelled();
    let before = there();
    std::fs::write(&path, crate::export::to_bytes(app.model.as_ref().unwrap(), &app.document_now(), "house.ifcx").unwrap()).unwrap();
    let _ = app.update(crate::app::Message::Saved(Ok((path.clone(), 0.1))));
    assert!(there() > before);
    assert_eq!(said(&app), (there(), there()));
    // and among others the size of all together
    let other = dir.path().join("square.obj");
    std::fs::write(&other, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    app.add_model(std::sync::Arc::new(crate::loaders::load(&other).unwrap()));
    std::fs::write(&path, [std::fs::read(&path).unwrap(), b"\n\n\n".to_vec()].concat()).unwrap();
    let _ = app.update(crate::app::Message::Saved(Ok((path.clone(), 0.1))));
    assert_eq!(app.model.as_ref().unwrap().file_size.get(), there() + std::fs::metadata(&other).unwrap().len());
}

#[test]
fn a_project_without_an_element_keeps_its_library() {
    let mut app = App::default();
    app.new_model("Level 0");
    app.library.materials.iter_mut().find(|m| m.key == "brick").expect("brick").colour = [1, 2, 3];
    let own = suite_library::objects::add(&mut app.library, ObjectGroup::Luminaire).expect("an object");
    assert!(app.library.choose_hatch_standard("nen47"));
    app.show_modelled();
    let back = opened(&app);
    assert_eq!(back.library.material("brick"), app.library.material("brick"));
    assert_eq!(back.library.object_type(&own), app.library.object_type(&own));
    assert_eq!(back.library.hatch_standard().map(|s| s.key.as_str()), Some("nen47"));
    assert_eq!(back.document.levels().len(), app.document.levels().len());
    assert!(!back.can_undo(), "opening a project is no step");
}

#[test]
fn a_library_is_kept_beside_an_element_of_one_material() {
    // (such an element names its material in the file, and stands before the library there)
    let mut app = modelled();
    let own = bim_library::BuildUp::new("wall.own", bim_library::Role::Wall, vec![bim_library::Layer::new("concrete", 0.217)]);
    app.library.add_buildup(own.clone()).unwrap();
    let mut shape = app.shape_for(crate::app::kinds::modeller::base::ModelTool::Wall, glam::DVec3::new(0.0, 5.0, 0.0), glam::DVec3::new(4.0, 5.0, 0.0));
    let bim_core::Shape::Planar(wall) = &mut shape else { panic!("a wall is planar") };
    *wall = wall.clone().with_build_up(bim_core::BuildUpDef::from_library(&app.library, "wall.own"));
    app.add_element("Wall", None, shape).expect("a wall of one material");
    let scene = app.model.clone().unwrap();
    let says = |id: &u64| scene.element_props(*id).iter().any(|(key, value)| key == "Material" && value == "concrete");
    assert!(scene.props.keys().any(says), "the wall says what it is made of");
    let back = opened(&app);
    assert_eq!(back.library.buildup("wall.own"), Some(&own));
    assert_eq!(back.library.materials, app.library.materials);
}

#[test]
fn a_new_project_does_not_get_the_types_of_the_project_before() {
    let mut app = App::default();
    // made before there is a project: the project's
    let first = suite_library::objects::add(&mut app.library, ObjectGroup::Luminaire).unwrap();
    app.new_model("Level 0");
    assert!(app.library.object_type(&first).is_some());
    app.library.materials[0].colour = [1, 2, 3];
    let _ = app.update(Message::NewModel("Level 0"));
    let start = Library::starter();
    assert_eq!((&app.library.materials, &app.library.object_types), (&start.materials, &start.object_types));
    assert!(!app.can_undo(), "a new project has nothing to take back");
}

#[test]
fn types_of_one_name_keep_their_numbers_through_a_save() {
    let mut app = modelled();
    let first = app.library.buildups[0].id.clone();
    // two copies of one build-up: a list tells them apart by a number, in the order they stand
    let copies: Vec<String> = (0..2).map(|_| suite_library::buildups::duplicate(&mut app.library, &first).expect("a copy")).collect();
    app.show_modelled();
    let back = opened(&app);
    for id in std::iter::once(&first).chain(&copies) {
        assert_eq!(back.library.name(id, Lang::En), app.library.name(id, Lang::En), "{id}");
    }
}

#[test]
fn a_copy_has_a_name_of_its_own_and_what_is_known_of_its_original() {
    let mut app = App::default();
    let priced = |app: &App, path: &str| app.library.cost(path).map(|(cost, _)| cost.material);
    let origin = bim_library::aspect::Origin { source: "own".into(), date: "2026-12-26".into(), region: None };
    let cost = |material: f64| bim_library::cost::Cost { unit: bim_library::cost::Unit::SquareMetre, currency: "EUR".into(), material, ..Default::default() };
    app.library.set_cost(&material_path("brick"), &cost(12.5), origin.clone()).unwrap();
    let copy = suite_library::materials::duplicate(&mut app.library, "brick").expect("a copy");
    assert_eq!(priced(&app, &material_path(&copy)), Some(12.5));
    // the copy's price is its own
    app.library.set_cost(&material_path(&copy), &cost(20.0), origin.clone()).unwrap();
    assert_eq!((priced(&app, &material_path("brick")), priced(&app, &material_path(&copy))), (Some(12.5), Some(20.0)));
    let id = app.library.buildups[0].id.clone();
    app.library.set_cost(&buildup_path(&id), &cost(80.0), origin).unwrap();
    let copy = suite_library::buildups::duplicate(&mut app.library, &id).expect("a copy");
    assert_eq!(priced(&app, &buildup_path(&copy)), Some(80.0));
    // removed, nothing of it stays behind
    let _ = app.buildup_update(BuildUpMessage::Pick(copy.clone()));
    let _ = app.buildup_update(BuildUpMessage::Remove);
    assert!(priced(&app, &buildup_path(&copy)).is_none() && !app.library.aspects.iter().any(|a| a.item == buildup_path(&copy)));

    // two copies of each kind with a name of its own: no two of one name
    let (object, service) = (app.library.object_types[0].id.clone(), app.library.service_types[0].id.clone());
    for _ in 0..2 {
        suite_library::objects::copy(&mut app.library, &object).unwrap();
        suite_library::services::copy(&mut app.library, &service).unwrap();
        suite_library::materials::add(&mut app.library).unwrap();
        let _ = app.material_update(MaterialMessage::AddStandard);
    }
    let alike = |names: Vec<&str>| names.len() - names.iter().collect::<std::collections::HashSet<_>>().len();
    for lang in Lang::ALL {
        assert_eq!(alike(app.library.object_types.iter().map(|o| o.name(lang)).collect()), 0);
        assert_eq!(alike(app.library.service_types.iter().map(|s| s.name(lang)).collect()), 0);
        assert_eq!(alike(app.library.materials.iter().map(|m| m.name(lang)).collect()), 0);
        assert_eq!(alike(app.library.hatch_standards.iter().map(|s| s.name(lang)).collect()), 0);
    }
}

/// A material and the first type of each kind of `library`: the path of its node, where it stands
/// and what picks it.
fn one_of_each(library: &Library) -> [(String, Category, Message); 8] {
    let (buildup, linear, system) = (library.buildups[0].id.clone(), library.linear_types[0].id.clone(), library.system_types[0].id.clone());
    let (object, connection, service, cover) = (library.object_types[0].clone(), library.connection_types[0].clone(), library.service_types[0].clone(), library.cover_types[0].id.clone());
    [
        (material_path("brick"), Category::Materials, Message::Material(MaterialMessage::Pick("brick".into()))),
        (LinkKind::BuildUp.path(&buildup), Category::Planar(library.buildups[0].role), Message::BuildUp(BuildUpMessage::Pick(buildup))),
        (LinkKind::Linear.path(&linear), Category::Linear(library.linear_types[0].role), Message::Profile(ProfileMessage::Pick(linear))),
        (LinkKind::System.path(&system), Category::Systems(library.system_types[0].group), Message::SystemType(SystemMessage::Pick(system))),
        (LinkKind::Object.path(&object.id), Category::Objects(object.group), Message::Object(ObjectMessage::Pick(object.id.clone()))),
        (LinkKind::Connection.path(&connection.id), Category::Connections(connection.family), Message::Connection(ConnectionMessage::Pick(connection.id.clone()))),
        (LinkKind::Service.path(&service.id), Category::Services(service.carrier), Message::Service(ServiceMessage::Pick(service.id.clone()))),
        (LinkKind::Cover.path(&cover), Category::Covers, Message::Service(ServiceMessage::PickCover(cover))),
    ]
}

#[test]
fn every_kind_of_type_has_a_mark_of_its_own_in_its_pane_and_typing_it_is_a_step() {
    use suite_library::sets::{Field, SetsMessage};
    let mut app = modelled();
    let l = Language::English;
    let each = one_of_each(&app.library);
    for (item, category, pick) in each.clone() {
        app.show_in_project(category);
        let _ = app.update(pick);
        let shows = |app: &App, words: &str| crate::app::test_ui_of(iced::Size::new(360.0, 4000.0), app.library_side(app.theme.palette(), l)).find(words).is_ok();
        assert_eq!(shows(&app, "Type mark"), category != Category::Materials, "{category:?}: a material is no type");
        if category == Category::Materials {
            continue;
        }
        for typed in ["T", "T-", "T-01"] {
            let _ = app.update(Message::Sets(SetsMessage::Typed(item.clone(), Field::Mark, typed.into())));
        }
        assert_eq!(app.library.mark(&item), Some("T-01"), "{category:?}");
        // typed letter by letter it is one step
        let _ = app.update(Message::Undo);
        assert_eq!(app.library.mark(&item), None, "{category:?}");
        let _ = app.update(Message::Redo);
        assert_eq!(app.library.mark(&item), Some("T-01"), "{category:?}");
    }
    // the file of the project has them all, each on its own type
    let back = opened(&app);
    assert_eq!(back.library.aspects.len(), each.len() - 1);
    for (item, category, _) in &each[1..] {
        assert_eq!(back.library.mark(item), Some("T-01"), "{category:?}");
    }
    // a blank mark is none
    let _ = app.update(Message::Sets(SetsMessage::Typed(each[1].0.clone(), Field::Mark, " ".into())));
    assert_eq!((app.library.mark(&each[1].0), opened(&app).library.mark(&each[1].0)), (None, None));
}

#[test]
fn every_kind_of_type_stands_beside_another_of_its_group_in_its_pane() {
    use bim_library::compare::Kind;
    let mut app = App::default();
    let l = Language::English;
    // (a project starts with one object of a group: a second to stand beside it)
    let mut second = app.library.object_types[0].clone();
    (second.id, second.names) = ("test.second".into(), bim_library::Names::same("second"));
    app.library.object_types.push(second);
    app.settle_modelled();
    let each = one_of_each(&app.library);
    for ((item, category, pick), kind) in each.into_iter().skip(1).zip(LinkKind::ALL) {
        app.show_in_project(category);
        let _ = app.update(pick);
        let shows = |app: &App, words: &str| crate::app::test_ui_of(iced::Size::new(360.0, 6000.0), app.library_side(app.theme.palette(), l)).find(words).is_ok();
        assert!(shows(&app, "Compare with"), "{category:?}");
        let id = app.library.ids(kind)[0].clone();
        assert_eq!(kind.path(&id), item);
        let (other, _) = app.library.comparable(Kind::from(kind), &id, Lang::En).into_iter().next().unwrap_or_else(|| panic!("another of {category:?}"));
        let differ = app.library.compare(Kind::from(kind), &id, &other, Lang::En).iter().filter(|r| !r.same()).count();
        let said = format!("Differences: {differ}");
        assert!(differ > 0 && !shows(&app, &said), "{category:?}");
        let _ = app.update(Message::Libraries(LibrariesMessage::Beside(Some(other))));
        assert!(shows(&app, &said), "{category:?}: {said}");
    }
    assert!(!app.can_undo(), "to look at two types changes nothing");
}

#[test]
fn every_kind_of_type_has_property_sets_of_its_own_in_its_pane() {
    use suite_library::sets::{Field, SetsMessage};
    let mut app = App::default();
    let l = Language::English;
    for (n, (item, category, pick)) in one_of_each(&app.library).into_iter().enumerate() {
        app.show_in_project(category);
        let _ = app.update(pick);
        let shows = |app: &App, words: &str| crate::app::test_ui_of(iced::Size::new(360.0, 4000.0), app.library_side(app.theme.palette(), l)).find(words).is_ok();
        assert!(shows(&app, "+ Property set") && !shows(&app, "Not taken."), "{category:?}");
        let _ = app.update(Message::Sets(SetsMessage::AddSet(item.clone())));
        for (field, typed) in [(Field::Set(0), "Office"), (Field::Property(0, 0), "Number"), (Field::Value(0, 0), "12")] {
            let _ = app.update(Message::Sets(SetsMessage::Typed(item.clone(), field, typed.into())));
        }
        assert!(shows(&app, "+ Property"), "{category:?}");
        assert_eq!(app.library.own_properties(&item), [("Office.Number".to_string(), "12".to_string())], "{category:?}");
        assert_eq!(app.library.aspects.len(), n + 1, "each on its own item");
    }
}

#[test]
fn a_change_of_a_property_set_is_a_step_and_what_does_not_hold_together_is_not_taken() {
    use suite_library::sets::{Field, SetsMessage};
    let mut app = App::default();
    let item = material_path("brick");
    let change = |app: &mut App, message: SetsMessage| {
        let _ = app.update(Message::Sets(message));
    };
    let typed = |app: &mut App, field: Field, typed: &str| {
        let _ = app.update(Message::Sets(SetsMessage::Typed(material_path("brick"), field, typed.into())));
    };
    change(&mut app, SetsMessage::AddSet(item.clone()));
    for word in ["O", "Of", "Office"] {
        typed(&mut app, Field::Set(0), word);
    }
    typed(&mut app, Field::Property(0, 0), "Number");
    typed(&mut app, Field::Value(0, 0), "12");
    // typing on in one field is one step; another field is another
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert_eq!((app.library.property_sets(&item)[0].name.as_str(), app.library.property_sets(&item)[0].properties[0].name.as_str()), ("Office", ""));
    let _ = app.update(Message::Undo);
    assert_eq!(app.library.property_sets(&item)[0].name, "");
    let _ = app.update(Message::Undo);
    assert!(app.library.property_sets(&item).is_empty());
    for _ in 0..4 {
        let _ = app.update(Message::Redo);
    }
    assert_eq!(app.library.own_properties(&item), [("Office.Number".to_string(), "12".to_string())]);
    // a second set of the same name stays in its field, with why, until it has one of its own
    change(&mut app, SetsMessage::AddSet(item.clone()));
    typed(&mut app, Field::Set(1), "Office");
    assert_eq!((app.library.property_sets(&item)[1].name.as_str(), app.sets_view.draft.clone(), app.sets_view.refused.is_some()), ("", Some((item.clone(), Field::Set(1), "Office".to_string())), true));
    typed(&mut app, Field::Set(1), "Office 2");
    assert_eq!((app.library.property_sets(&item)[1].name.as_str(), app.sets_view.draft.clone(), app.sets_view.refused.clone()), ("Office 2", None, None));
    // a row and a set less; a place that is not there changes nothing
    change(&mut app, SetsMessage::AddProperty(item.clone(), 0));
    change(&mut app, SetsMessage::RemoveProperty(item.clone(), 0, 0));
    change(&mut app, SetsMessage::RemoveProperty(item.clone(), 0, 7));
    change(&mut app, SetsMessage::RemoveSet(item.clone(), 7));
    assert_eq!(app.library.property_sets(&item).iter().map(|s| s.properties.len()).collect::<Vec<_>>(), [1, 1]);
    change(&mut app, SetsMessage::RemoveSet(item.clone(), 1));
    change(&mut app, SetsMessage::RemoveSet(item.clone(), 0));
    assert!(app.library.aspects.is_empty());
}

#[test]
fn a_material_only_a_pipe_is_made_of_is_not_removed() {
    let mut app = App::default();
    let _ = suite_library::materials::add(&mut app.library);
    let key = app.library.materials.last().map(|m| m.key.clone()).expect("the material");
    let id = suite_library::services::copy(&mut app.library, "pipe.copper").expect("a copy");
    app.library.service_types.iter_mut().find(|s| s.id == id).unwrap().material = key.clone();
    let _ = app.material_update(MaterialMessage::Pick(key.clone()));
    let _ = app.material_update(MaterialMessage::Remove);
    assert_eq!((app.library.material(&key).is_some(), app.material_view.in_use), (true, Some(1)));
    // its pane says what it is used by
    let mut pane = crate::app::test_ui_of(iced::Size::new(360.0, 3000.0), app.material_pane(app.theme.palette(), Language::English));
    assert!(pane.find("Services 1").is_ok());
    drop(pane);
    app.library.remove_type(LinkKind::Service, &id);
    let _ = app.material_update(MaterialMessage::Remove);
    assert!(app.library.material(&key).is_none());
}

#[test]
fn a_search_finds_every_kind_of_thing_by_its_words_its_accents_and_other_words_for_it() {
    let mut app = App::default();
    let l = Language::Dutch;
    let has = |app: &App, typed: &str, fits: &dyn Fn(&Item) -> bool| app.library_search(typed, l).iter().any(|f| fits(&f.item));
    // an object, by its name, by another word for it and by its name in English
    for typed in ["armatuur", "lamp", "luminaire"] {
        assert!(has(&app, typed, &|i| matches!(i, Item::Kept(Shelf::Project, Category::Objects(ObjectGroup::Luminaire), _))), "{typed}");
    }
    // the kinds a search passed over
    assert!(has(&app, "pipe.copper", &|i| matches!(i, Item::Kept(_, Category::Services(_), id) if id == "pipe.copper")));
    assert!(has(&app, "fin-plate.m20-3", &|i| matches!(i, Item::Kept(_, Category::Connections(_), id) if id == "steel.fin-plate.m20-3")));
    let (set, template, code) = (app.library.drawing_sets[0].clone(), app.library.view_templates[0].clone(), app.library.codes[0].clone());
    assert!(has(&app, set.name(Lang::Nl), &|i| *i == Item::Kept(Shelf::Project, Category::DrawingSets, set.key.clone())));
    assert!(has(&app, template.name(Lang::Nl), &|i| *i == Item::Kept(Shelf::Project, Category::ViewTemplates, template.key.clone())));
    assert!(has(&app, code.name(Lang::Nl), &|i| *i == Item::Kept(Shelf::Project, Category::Codes, code.code.clone())));
    // whatever the accents, on either side
    let key = suite_library::materials::add(&mut app.library).unwrap();
    app.library.materials.iter_mut().find(|m| m.key == key).unwrap().names = bim_library::Names::same("Travertin crème");
    let found = |i: &Item| *i == Item::Material(Shelf::Project, key.clone());
    assert!(has(&app, "creme travertin", &found) && has(&app, "CRÈME", &found) && has(&app, "travertîn", &found));
    // what holds the typed words comes before what is only another word for them
    let walls = app.library_search("wand", l);
    let first = |fits: &dyn Fn(&str) -> bool| walls.iter().position(|f| fits(&f.name.to_lowercase()));
    assert!(walls.len() <= 60 && first(&|name| name.contains("wand")) == Some(0), "{walls:?}");
}

#[test]
fn a_found_object_connection_or_service_shows_picked_where_it_lives() {
    let mut app = App::default();
    let l = Language::English;
    let look = |app: &mut App, shelf: Shelf, category: Category, id: &str| {
        let _ = app.libraries_update(LibrariesMessage::Search(id.into()));
        // the page has a tile of each
        let _ = crate::app::test_ui_of(iced::Size::new(1200.0, 800.0), app.libraries_page(app.theme.palette(), l));
        let _ = app.libraries_update(LibrariesMessage::Look(Item::Kept(shelf, category, id.into())));
        assert_eq!((app.category(), app.libraries.query.as_str()), (category, ""));
    };
    let steel = app.library.connection_type("steel.fin-plate.m20-3").unwrap().family;
    look(&mut app, Shelf::Project, Category::Connections(steel), "steel.fin-plate.m20-3");
    assert_eq!((app.libraries.source, app.connection_view.picked.as_deref()), (Source::Project, Some("steel.fin-plate.m20-3")));
    look(&mut app, Shelf::General, Category::Objects(ObjectGroup::Luminaire), "object.luminaire");
    assert_eq!((app.libraries.source, app.object_view.picked.as_deref()), (Source::General, Some("object.luminaire")));
    assert_eq!(app.connection_view.picked, None, "one editor at a time");
    let cover = app.library.cover_types[0].id.clone();
    look(&mut app, Shelf::Project, Category::Covers, &cover);
    assert_eq!((app.service_view.cover.clone(), app.object_view.picked.clone()), (Some(cover), None));
    let set = app.library.drawing_sets[0].key.clone();
    look(&mut app, Shelf::Project, Category::DrawingSets, &set);
    assert_eq!(app.drawing_set_view.picked, Some(set));
    let code = app.library.codes[0].code.clone();
    look(&mut app, Shelf::Project, Category::Codes, &code);
    assert_eq!((app.code_view.picked.clone(), app.drawing_set_view.picked.clone()), (Some(code), None));
}

#[test]
fn an_editor_forgets_what_was_typed_when_another_thing_is_picked() {
    let mut app = App::default();
    app.object_update(ObjectMessage::Add(ObjectGroup::Luminaire));
    app.object_update(ObjectMessage::Typed(ObjectField::Size(0), "12a".into()));
    assert!(app.object_view.draft.is_some());
    let _ = app.libraries_update(LibrariesMessage::Category(Category::Materials));
    assert_eq!((app.object_view.picked.clone(), app.object_view.draft.clone()), (None, None));
    app.connection_update(ConnectionMessage::Pick("steel.fin-plate.m20-3".into()));
    app.connection_update(ConnectionMessage::Copy);
    app.connection_update(ConnectionMessage::Typed(ConnectionField::Thickness, "12a".into()));
    app.connection_update(ConnectionMessage::Pick("steel.fin-plate.m20-4".into()));
    assert_eq!(app.connection_view.draft, None);
}

#[test]
fn a_connection_gets_a_name_of_its_own_and_the_rule_s_again() {
    let mut app = App::default();
    app.connection_update(ConnectionMessage::Pick("steel.fin-plate.m20-3".into()));
    app.connection_update(ConnectionMessage::Copy);
    let id = app.connection_view.picked.clone().unwrap();
    let of = |app: &App| -> ConnectionType { app.library.connection_type(&id).cloned().unwrap() };
    let by_rule = of(&app).name(Lang::En);
    app.connection_update(ConnectionMessage::Typed(ConnectionField::Name, "Beam to gutter ".into()));
    assert_eq!((of(&app).name(Lang::En), of(&app).name(Lang::Nl)), ("Beam to gutter".to_string(), "Beam to gutter".to_string()));
    assert_eq!(app.connection_view.draft, Some((ConnectionField::Name, "Beam to gutter ".into())), "the space stays in the field");
    // a copy of a named one is told apart; one named by the rule keeps the rule
    app.connection_update(ConnectionMessage::Copy);
    let copy = app.connection_view.picked.clone().unwrap();
    assert_eq!(app.library.connection_type(&copy).unwrap().name(Lang::En), "Beam to gutter 2");
    app.connection_update(ConnectionMessage::Pick(id.clone()));
    app.connection_update(ConnectionMessage::Typed(ConnectionField::Name, String::new()));
    assert_eq!((of(&app).name(Lang::En), of(&app).names), (by_rule, None));
}

#[test]
fn a_connection_of_the_project_is_given_a_code_and_a_material() {
    let mut app = App::default();
    app.connection_update(ConnectionMessage::Pick("steel.fin-plate.m20-3".into()));
    app.connection_update(ConnectionMessage::Copy);
    let id = app.connection_view.picked.clone().unwrap();
    app.connection_update(ConnectionMessage::Coded(Some("23".into())));
    app.connection_update(ConnectionMessage::Made(Some("aluminium".into())));
    let read = bim_library::ifcx::read(&bim_library::ifcx::file(&app.library, "test", "test", "2026-12-26T00:00:00Z")).expect("the library reads");
    let now = read.connection_type(&id).unwrap();
    assert_eq!((now.nlsfb().as_deref(), now.material.as_deref()), (Some("23"), Some("aluminium")));
    app.connection_update(ConnectionMessage::Coded(None));
    assert_eq!(app.library.connection_type(&id).unwrap().nlsfb().as_deref(), Some("28"), "its family's again");
}

#[test]
fn a_code_typed_anew_moves_the_connections_and_services_that_had_it() {
    let mut app = App::default();
    let code = app.library.codes.last().unwrap().code.clone();
    let (connection, service) = (app.library.connection_types[0].id.clone(), app.library.service_types[0].id.clone());
    app.library.connection_types[0].code = Some(code.clone());
    app.library.service_types[0].code = Some(code.clone());
    let names = suite_library::codes::type_names(&app.library, &code, Lang::En);
    assert!(names.contains(&app.library.connection_types[0].name(Lang::En)) && names.contains(&app.library.service_types[0].name(Lang::En).to_string()), "{names:?}");
    suite_library::codes::recode(&mut app.library, &code, "21.99").expect("a free code");
    assert_eq!((app.library.connection_type(&connection).unwrap().code.as_deref(), app.library.service_type(&service).unwrap().code.as_deref()), (Some("21.99"), Some("21.99")));
}

#[test]
fn each_edit_of_the_library_is_one_step_to_take_back() {
    let mut app = App::default();
    let start = |app: &App| -> Library { app.library.clone() };
    let pick = |id: &str| id.to_string();
    // what is edited is a copy: a type every project starts with follows the general library
    let (buildup, linear, system) = (app.library.buildups[0].id.clone(), app.library.linear_types[0].id.clone(), app.library.system_types[0].id.clone());
    let (object, service) = (app.library.object_types[0].id.clone(), app.library.service_types[0].id.clone());
    let (set, template) = (app.library.drawing_sets[0].key.clone(), app.library.view_templates[0].key.clone());
    let mut steps: Vec<Vec<Message>> = vec![
        vec![Message::Material(MaterialMessage::Pick("brick".into())), Message::Material(MaterialMessage::Duplicate)],
        vec![Message::Material(MaterialMessage::Hatch(HatchKind::Generic))],
        vec![Message::Material(MaterialMessage::AddStandard)],
        vec![Message::Material(MaterialMessage::Remove)],
        vec![Message::BuildUp(BuildUpMessage::Pick(pick(&buildup))), Message::BuildUp(BuildUpMessage::Duplicate)],
        vec![Message::BuildUp(BuildUpMessage::Named("another".into()))],
        vec![Message::BuildUp(BuildUpMessage::Remove)],
        vec![Message::Profile(ProfileMessage::Pick(pick(&linear))), Message::Profile(ProfileMessage::Duplicate)],
        vec![Message::Profile(ProfileMessage::Remove)],
        vec![Message::SystemType(SystemMessage::Pick(pick(&system))), Message::SystemType(SystemMessage::Duplicate)],
        vec![Message::SystemType(SystemMessage::Remove)],
        vec![Message::Object(ObjectMessage::Pick(pick(&object))), Message::Object(ObjectMessage::Copy)],
        vec![Message::Object(ObjectMessage::Typed(ObjectField::Base, "1234,5".into()))],
        vec![Message::Object(ObjectMessage::Remove)],
        vec![Message::Connection(ConnectionMessage::Pick("steel.fin-plate.m20-3".into())), Message::Connection(ConnectionMessage::Favourite)],
        vec![Message::Connection(ConnectionMessage::Copy)],
        vec![Message::Connection(ConnectionMessage::Typed(ConnectionField::Name, "another".into()))],
        vec![Message::Connection(ConnectionMessage::Remove)],
    ];
    steps.push(vec![Message::Libraries(LibrariesMessage::Look(Item::Kept(Shelf::Project, Category::Services(app.library.service_types[0].carrier), service))), Message::Service(ServiceMessage::Copy)]);
    steps.push(vec![Message::Service(ServiceMessage::Typed(ServiceField::Name(Lang::En), "another".into()))]);
    steps.push(vec![Message::Service(ServiceMessage::Remove)]);
    steps.push(vec![Message::Libraries(LibrariesMessage::Look(Item::Kept(Shelf::Project, Category::DrawingSets, set.clone()))), Message::DrawingSet(DrawingSetMessage::Copy(set))]);
    steps.push(vec![Message::DrawingSet(DrawingSetMessage::Remove)]);
    steps.push(vec![Message::Libraries(LibrariesMessage::Look(Item::Kept(Shelf::Project, Category::ViewTemplates, template.clone()))), Message::ViewTemplate(ViewTemplateMessage::Copy(template))]);
    steps.push(vec![Message::ViewTemplate(ViewTemplateMessage::Remove)]);
    steps.push(vec![Message::Libraries(LibrariesMessage::Look(Item::Kept(Shelf::Project, Category::Codes, "21".into()))), Message::Code(CodeMessage::Add)]);
    steps.push(vec![Message::Code(CodeMessage::Remove)]);
    let mut before = vec![start(&app)];
    for step in steps {
        let said = format!("{step:?}");
        for message in step {
            let _ = app.update(message);
        }
        assert_ne!(before.last(), Some(&app.library), "{said} changes the library");
        before.push(start(&app));
    }
    // taken back one by one, and made again
    for library in before.iter().rev().skip(1) {
        let _ = app.update(Message::Undo);
        assert!(app.library == *library, "a step back is the library of before the edit");
    }
    assert!(!app.can_undo());
    for library in before.iter().skip(1) {
        let _ = app.update(Message::Redo);
        assert!(app.library == *library);
    }
}

#[test]
fn a_maker_typed_key_by_key_is_one_step() {
    use crate::app::kinds::library::materials::MakerProp;
    let mut app = App::default();
    let _ = app.update(Message::Material(MaterialMessage::Pick("brick".into())));
    let typed = |prop| Message::Material(MaterialMessage::MakerData(prop, "a".into()));
    assert_eq!(app.typing_of(&typed(MakerProp::Name)), Some(Typing::MaterialMaker("brick".into())));
}
