#![allow(dead_code)]
use suite_library::objects::*;
use crate::app::ext::*;
use suite_library::{Category, Shelf};
use crate::app::{App, Message};
use bim_library::lod::Lod;
use bim_library::object::{ObjectGroup, ObjectType};
use bim_library::{Lang, Library};
use openaec_ui::Language;


use bim_library::Names;

#[test]
fn the_library_shows_its_objects_by_group_and_the_pane_the_picked_one() {
    let mut app = App::default();
    let p = app.theme.palette();
    // the starter has a generic object of each group, and the kinds of appliance beside it
    for group in ObjectGroup::ALL {
        assert_eq!(app.object_tiles(p, Language::English, &app.library, group).len(), app.library.object_types_of(group).count(), "{group:?}");
        assert!(app.library.object_types_of(group).next().is_some(), "{group:?}");
    }
    assert_eq!(app.library.object_types_of(ObjectGroup::Sanitary).map(|o| o.names.en.as_str()).collect::<Vec<_>>(), ["toilet", "basin", "shower"]);
    assert_eq!(size_text([0.88, 0.04, 2.315]), "880 × 40 × 2315");
    // an object of another library is shown, with the way to take it
    app.object_update(ObjectMessage::Pick("object.luminaire".into()));
    let other = Library::starter();
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.object_pane(p, Language::English, &other, Shelf::General));
    assert!(pane.find("luminaire").is_ok() && pane.find("electrical and lighting · luminaires").is_ok() && pane.find("600 × 600 × 80 mm").is_ok());
    assert!(pane.find("200 · generic element, approximate").is_ok() && pane.find("IfcLightFixture · POINTSOURCE").is_ok() && pane.find("63 · lighting").is_ok() && pane.find("Take into the project").is_ok());
    // one of the project is edited
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1100.0), app.object_pane(p, Language::English, &app.library, Shelf::Project));
    for shown in ["electrical and lighting · luminaires", "IfcLightFixture · POINTSOURCE", "Width (mm)", "Underside above floor (mm)", "IFC predefined type", "Properties", "+ Property", "Copy", "Remove"] {
        assert!(pane.find(shown).is_ok(), "{shown}");
    }
}

#[test]
fn the_pane_of_an_object_shows_it_at_each_level_of_detail() {
    let mut app = App::default();
    let p = app.theme.palette();
    let dutch = bim_library::dutch::library();
    let id = "nl.door.inner-880x2315";
    app.object_update(ObjectMessage::Pick(id.into()));
    let shown = ["Levels of detail", "LOD 200", "LOD 350", "LOD 500", "3 data", "Data per level of detail", "LeafWidth: 880 mm"];
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1100.0), app.object_pane(p, Language::English, &dutch, Shelf::Netherlands));
    for text in shown {
        assert!(pane.find(text).is_ok(), "{text}");
    }
    drop(pane);
    // and that of the project, where it is edited
    app.library.merge(&dutch);
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1900.0), app.object_pane(p, Language::English, &app.library, Shelf::Project));
    for text in shown {
        assert!(pane.find(text).is_ok(), "{text}");
    }
    // a frame is as wide there as in the model
    assert_eq!(bim_library::detail::FRAME_WIDTH, bim_core::element::FRAME_WIDTH);
}

#[test]
fn an_object_of_the_project_is_added_edited_and_copied() {
    let mut app = App::default();
    let before = app.library.object_types.len();
    app.object_update(ObjectMessage::Add(ObjectGroup::Luminaire));
    let id = app.object_view.picked.clone().expect("the new object is picked");
    assert_eq!((id.as_str(), app.library.object_types.len(), app.category()), ("project.object.1", before + 1, Category::Objects(ObjectGroup::Luminaire)));
    let object = |app: &App, id: &str| app.library.object_type(id).cloned().expect("the object");
    // typed fields are taken as they hold together: a name, a size with a comma, a height
    app.object_update(ObjectMessage::Typed(Field::Name(Lang::En), "line luminaire 1200".into()));
    app.object_update(ObjectMessage::Typed(Field::Size(0), "1200".into()));
    app.object_update(ObjectMessage::Typed(Field::Size(1), "62,5".into()));
    app.object_update(ObjectMessage::Typed(Field::Base, "2600".into()));
    let now = object(&app, &id);
    // (the project has the starter library's luminaire already: the new one's names say it is another)
    assert_eq!((now.name(Lang::En), now.name(Lang::Nl), now.size, now.base), ("line luminaire 1200", "armatuur 2", [1.2, 0.0625, 0.08], 2.6));
    assert_eq!((app.object_view.draft.clone(), app.object_view.refused.clone()), (None, None));
    // what does not hold together stays in the field; the object keeps what it had
    app.object_update(ObjectMessage::Typed(Field::Size(2), "8o".into()));
    assert_eq!((object(&app, &id).size[2], app.object_view.draft.clone(), app.object_view.refused.is_some()), (0.08, Some((Field::Size(2), "8o".into())), false), "no number");
    app.object_update(ObjectMessage::Typed(Field::Size(2), "0".into()));
    assert!(object(&app, &id).size[2] == 0.08 && app.object_view.refused.is_some(), "a box has a height");
    app.object_update(ObjectMessage::Typed(Field::Name(Lang::De), String::new()));
    assert!(object(&app, &id).name(Lang::De) == "Leuchte 2" && app.object_view.draft == Some((Field::Name(Lang::De), String::new())));
    app.object_update(ObjectMessage::Typed(Field::Size(2), "60".into()));
    assert_eq!((object(&app, &id).size[2], app.object_view.draft.clone(), app.object_view.refused.clone()), (0.06, None, None));
    // its level, its code, its material and its predefined type
    app.object_update(ObjectMessage::Level(Lod::L300));
    app.object_update(ObjectMessage::Coded(Some("63.1".into())));
    let material = app.library.materials[0].key.clone();
    app.object_update(ObjectMessage::Made(Some(material.clone())));
    app.object_update(ObjectMessage::Typed(Field::Predefined, "directionsource".into()));
    let now = object(&app, &id);
    assert_eq!((now.lod, now.code.as_deref(), now.material.as_deref(), now.ifc().2.as_str()), (Lod::L300, Some("63.1"), Some(material.as_str()), "DIRECTIONSOURCE"));
    app.object_update(ObjectMessage::Made(Some("no such material".into())));
    assert!(object(&app, &id).material.as_deref() == Some(material.as_str()) && app.object_view.refused.is_some());
    app.object_update(ObjectMessage::Typed(Field::Predefined, "not a type".into()));
    assert_eq!(object(&app, &id).predefined.as_deref(), Some("DIRECTIONSOURCE"));
    app.object_update(ObjectMessage::Typed(Field::Predefined, String::new()));
    assert_eq!(object(&app, &id).ifc().2, "POINTSOURCE", "its group's again");
    // properties: added, named, valued, removed
    app.object_update(ObjectMessage::AddProperty);
    app.object_update(ObjectMessage::Typed(Field::Property(0), "Power".into()));
    app.object_update(ObjectMessage::Typed(Field::Value(0), "36 W".into()));
    app.object_update(ObjectMessage::AddProperty);
    app.object_update(ObjectMessage::Typed(Field::Value(4), "x".into()));
    assert_eq!(object(&app, &id).properties, [("Power".to_string(), "36 W".to_string()), (String::new(), String::new())]);
    app.object_update(ObjectMessage::RemoveProperty(1));
    app.object_update(ObjectMessage::RemoveProperty(7));
    assert_eq!(object(&app, &id).properties.len(), 1);
    // the code's types count it: one code, many types
    assert!(app.library.coded("63.1", false) == [id.as_str()] && app.library.coded("63", true).contains(&id.as_str()) && suite_library::codes::type_names(&app.library, "63.1", Lang::En).contains(&"line luminaire 1200".to_string()));
    // typing in one field is one step to take back; another field is another
    let typing = |field: Field| app.typing_of(&Message::Object(ObjectMessage::Typed(field, "1".into())));
    assert_eq!(typing(Field::Size(0)), Some(crate::app::undo::Typing::Object(id.clone(), Field::Size(0))));
    assert!(typing(Field::Size(0)) != typing(Field::Size(1)) && app.typing_of(&Message::Object(ObjectMessage::Copy)).is_none());
    // a copy stands beside it under an id of its own, and is the one picked
    app.object_update(ObjectMessage::Copy);
    let twin = app.object_view.picked.clone().expect("the copy is picked");
    let at = |id: &str| app.library.object_types.iter().position(|o| o.id == id).expect("there");
    assert_eq!((twin.as_str(), at(&twin)), ("project.object.2", at(&id) + 1));
    assert_eq!((object(&app, &twin).name(Lang::En), object(&app, &twin).name(Lang::Nl)), ("line luminaire 1200 2", "armatuur 3"));
    assert_eq!(ObjectType { id: id.clone(), names: object(&app, &id).names, ..object(&app, &twin) }, object(&app, &id));
    // the edited object is written and read back as it is
    let read = bim_library::ifcx::read(&bim_library::ifcx::file(&app.library, "test", "test", "2026-01-01T00:00:00Z")).expect("the library reads");
    assert_eq!(read.object_type(&id), app.library.object_type(&id));
    app.object_update(ObjectMessage::Remove);
    app.object_update(ObjectMessage::Pick(id.clone()));
    app.object_update(ObjectMessage::Remove);
    assert_eq!((app.library.object_types.len(), app.object_view.picked.clone()), (before, None));
}

#[test]
fn an_object_is_taken_into_the_project_and_removed() {
    let mut app = App::default();
    let mut other = Library::starter();
    let mut valve = ObjectType::new("nl.air-terminal.extract-valve-125", ObjectGroup::AirTerminal, Names::new("afzuigventiel Ø125", "extract valve Ø125", "Abluftventil Ø125", "bouche d'extraction Ø125"), [0.155, 0.155, 0.05]);
    valve.lod = Lod::L300;
    other.add_object_type(valve).unwrap();
    let before = app.library.object_types.len();
    assert_eq!(take(&mut app.library, &other, "nl.air-terminal.extract-valve-125").as_deref(), Ok("nl.air-terminal.extract-valve-125"));
    assert_eq!(app.library.object_types.len(), before + 1);
    // not twice, and not what the other library lacks
    assert!(take(&mut app.library, &other, "nl.air-terminal.extract-valve-125").is_err() && take(&mut app.library, &other, "none").is_err());
    app.object_update(ObjectMessage::Pick("nl.air-terminal.extract-valve-125".into()));
    app.object_update(ObjectMessage::Remove);
    assert_eq!((app.library.object_types.len(), app.object_view.picked.clone()), (before, None));
}

#[test]
fn a_door_says_whether_it_is_external_and_its_fire_rating_in_its_editor() {
    let mut app = App::default();
    let l = Language::English;
    let id = app.library.object_types.iter().find(|t| t.group == ObjectGroup::Door).unwrap().id.clone();
    app.object_update(ObjectMessage::Pick(id.clone()));
    let of = |app: &App| app.library.object_type(&id).unwrap().clone();
    app.object_update(ObjectMessage::External(Some(true)));
    app.object_update(ObjectMessage::FireRating(" EW 30 ".into()));
    app.object_update(ObjectMessage::Bearing(Some(true)));
    let door = of(&app);
    assert_eq!((door.is_external(), door.delivery.fire_rating.as_deref(), door.delivery.load_bearing), (true, Some("EW 30"), None));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.object_editor(app.theme.palette(), l, &door));
        assert!(pane.find("External").is_ok() && pane.find("Fire rating").is_ok() && pane.find("Loadbearing").is_err());
    }
    app.object_update(ObjectMessage::External(None));
    app.object_update(ObjectMessage::FireRating("".into()));
    assert!(of(&app).delivery.is_empty());
    // a connector that is not right is told in the pane
    app.object_update(ObjectMessage::Pick(app.library.object_types.iter().find(|t| t.group == ObjectGroup::HeatEmitter).unwrap().id.clone()));
    app.object_update(ObjectMessage::AddConnector);
    let picked = |app: &App| app.library.object_type(app.object_view.picked.as_ref().unwrap()).unwrap().clone();
    let unit = picked(&app);
    let wide = 2.0 * unit.size[2] * 1000.0;
    let edge = "The connector stands over the edge of its side.";
    let pane = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), app.object_editor(app.theme.palette(), l, &picked(app))).find(edge).is_ok();
    assert!(!pane(&app));
    app.object_update(ObjectMessage::Typed(Field::Connector(0, 2), wide.to_string()));
    assert!(pane(&app));
    // a fitting has no such fields
    let basin = app.library.object_types.iter().find(|t| t.group == ObjectGroup::Sanitary).unwrap().clone();
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.object_editor(app.theme.palette(), l, &basin));
    assert!(pane.find("Fire rating").is_err());
}

#[test]
fn the_highest_flow_of_a_type_is_typed_and_taken_away() {
    let mut app = App::default();
    let id = suite_library::objects::add(&mut app.library, bim_library::object::ObjectGroup::VentilationUnit).unwrap();
    app.object_view.picked = Some(id.clone());
    let limits = |app: &App| app.library.object_type(&id).map(|o| (o.most_flow, o.most_pressure)).unwrap();
    app.object_update(ObjectMessage::Typed(Field::Flow, "1200".into()));
    app.object_update(ObjectMessage::Typed(Field::Pressure, "150,5".into()));
    assert_eq!(limits(&app), (Some(1200.0), Some(150.5)));
    // nothing, a word or below zero: the first takes it away, the others leave it
    app.object_update(ObjectMessage::Typed(Field::Flow, "much".into()));
    app.object_update(ObjectMessage::Typed(Field::Pressure, "-1".into()));
    assert_eq!(limits(&app), (Some(1200.0), Some(150.5)));
    app.object_update(ObjectMessage::Typed(Field::Flow, String::new()));
    assert_eq!(limits(&app), (None, Some(150.5)));
}
