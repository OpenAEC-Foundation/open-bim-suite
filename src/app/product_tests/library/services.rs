#![allow(dead_code)]
use suite_library::services::*;
use crate::app::ext::*;
use suite_library::{Category, Shelf};
use crate::app::{App, Message};
use bim_library::service::{BendStyle, Carrier, Joint, Size, TeeStyle};
use bim_library::{Lang, Library};
use openaec_ui::Language;


use bim_library::profile::{LinearRole, ProfileShape};

use bim_library::service::{CoverType, Place};

fn show(app: &mut App, category: Category) {
    app.show_in_project(category);
}

#[test]
fn the_library_shows_its_service_types_by_what_they_carry_and_the_pane_the_picked_one() {
    let mut app = App::default();
    let p = app.theme.palette();
    let l = Language::English;
    let per: Vec<usize> = Carrier::ALL.iter().map(|carrier| app.service_tiles(p, l, &app.library, *carrier).len()).collect();
    assert_eq!(per, [3, 11, 2, 2, 2]);
    assert_eq!(app.cover_tiles(p, l, &app.library).len(), app.library.cover_types.len());
    let starter = Library::starter();
    let of = |id: &str| starter.service_type(id).cloned().expect("the type");
    assert_eq!((range(&of("pipe.steel-threaded")), range(&of("duct.rectangular-galvanised")), range(&of("pipe.copper"))), ("Ø DN 15 – Ø DN 150".to_string(), "200x100 – 1200x600".to_string(), "Ø 12 – Ø 54".to_string()));
    app.service_update(ServiceMessage::Pick("pipe.steel-threaded".into()));
    let finds = |app: &App, library: &Library, shelf: Shelf, all: &[&str]| {
        let mut pane = crate::app::test_ui_of(iced::Size::new(360.0, 1400.0), app.service_pane(p, l, library, shelf));
        for shown in all {
            assert!(pane.find(*shown).is_ok(), "{shown}");
        }
    };
    // of another library: its series, its fittings, and the way to take it
    finds(&app, &starter, Shelf::General, &["Steel tube, threaded, medium series", "pipes · round · steel", "pipe.steel-threaded", "EN 10255", "56 · heat distribution", "elbow, radius 1.5 × the size", "threaded", "Sizes: nominal, outside diameter, wall (mm)", "DN 25 · Ø 33.7 · wall 3.2 · inside 27.3", "Take into the project"]);
    // of the project: its names, its fittings and its sizes to change
    finds(&app, &app.library, Shelf::Project, &["Deutsch", "Bend radius (× the size)", "Branch", "Transition", "Joint", "+ Size", "Copy", "Remove"]);
    // a rectangular duct has a height to its sizes; nothing picked shows the hint
    app.service_update(ServiceMessage::Pick("duct.rectangular-galvanised".into()));
    finds(&app, &starter, Shelf::General, &["Sizes: nominal, width, height, wall (mm)", "400x200 · 400 x 200 · wall 0.8 · inside 398.4"]);
    app.service_view = ServiceView::default();
    finds(&app, &starter, Shelf::General, &["Click a type to see its sizes and fittings."]);
    // a cover: where it is, what of, how thick
    app.service_update(ServiceMessage::PickCover("lining.mineral-wool-25".into()));
    let mut pane = crate::app::test_ui_of(iced::Size::new(360.0, 400.0), app.cover_pane(p, l, &starter, Shelf::General));
    for shown in ["Lining mineral wool 25 mm", "inside a duct", "lining.mineral-wool-25", "mineral wool", "Thickness (mm)", "Take into the project"] {
        assert!(pane.find(shown).is_ok(), "{shown}");
    }
}

#[test]
fn a_type_is_made_from_an_existing_one_and_its_sizes_and_fittings_changed() {
    let mut app = App::default();
    show(&mut app, Category::Services(Carrier::Pipe));
    let before = app.library.service_types.len();
    app.service_update(ServiceMessage::Pick("pipe.copper".into()));
    app.service_update(ServiceMessage::Copy);
    let key = app.service_view.picked.clone().expect("the copy is picked");
    assert_eq!((key.as_str(), app.library.service_types.len()), ("project.service.1", before + 1));
    let of = |app: &App, id: &str| app.library.service_type(id).cloned().expect("the type");
    // its name, a size and its fittings; a round size stays round
    app.service_update(ServiceMessage::Typed(Field::Name(Lang::En), "Copper tube, hard".into()));
    app.service_update(ServiceMessage::Typed(Field::Wall(3), "1,2".into()));
    app.service_update(ServiceMessage::Typed(Field::Width(7), "66.7".into()));
    app.service_update(ServiceMessage::Typed(Field::Nominal(7), "66.7".into()));
    app.service_update(ServiceMessage::Bend(BendStyle::Bent));
    app.service_update(ServiceMessage::Joint(Joint::Solder));
    app.service_update(ServiceMessage::Typed(Field::Radius, "3".into()));
    app.service_update(ServiceMessage::Typed(Field::Length, "3000".into()));
    let made = of(&app, &key);
    assert_eq!(made.length, Some(3.0));
    assert_eq!((made.name(Lang::En), made.sizes[3].wall, made.sizes[7].clone()), ("Copper tube, hard", 0.0012, Size::round("66.7", 66.7, 1.5)));
    assert_eq!((made.fittings.bend, made.fittings.joint, made.fittings.radius, made.fittings.tee), (BendStyle::Bent, Joint::Solder, 3.0, TeeStyle::Tee));
    assert!(app.service_view.draft.is_none() && app.service_view.refused.is_none());
    // without a length it is sold in it has none
    app.service_update(ServiceMessage::Typed(Field::Length, " ".into()));
    assert_eq!(of(&app, &key).length, None);
    // a height typed on a round type is not taken; a space at an end stays in the field
    app.service_update(ServiceMessage::Typed(Field::Height(0), "20".into()));
    assert_eq!((of(&app, &key).sizes[0].height, app.service_view.draft.clone()), (0.012, Some((Field::Height(0), "20".into()))));
    app.service_update(ServiceMessage::Typed(Field::Name(Lang::Nl), "Koperen buis ".into()));
    assert_eq!((of(&app, &key).name(Lang::Nl).to_string(), app.service_view.draft.clone()), ("Koperen buis".to_string(), Some((Field::Name(Lang::Nl), "Koperen buis ".into()))));
    // what is no size stays in the field; the type keeps what it had
    app.service_update(ServiceMessage::Typed(Field::Wall(0), "6".into()));
    assert!(of(&app, &key).sizes[0].wall == 0.001 && app.service_view.refused.is_some());
    assert_eq!(app.service_view.draft, Some((Field::Wall(0), "6".into())));
    app.service_update(ServiceMessage::Typed(Field::Nominal(1), "12".into()));
    assert!(of(&app, &key).sizes[1].nominal == "15" && app.service_view.refused.is_some(), "a size twice");
    app.service_update(ServiceMessage::Typed(Field::Wall(0), "een".into()));
    assert_eq!((app.service_view.draft.clone(), app.service_view.refused.clone()), (Some((Field::Wall(0), "een".into())), None), "no number");
    // a size more, like the last and named apart; then one less
    app.service_update(ServiceMessage::AddSize);
    assert_eq!(of(&app, &key).sizes.iter().rev().take(2).map(|s| s.nominal.clone()).collect::<Vec<_>>(), ["66.7 (2)", "66.7"]);
    app.service_update(ServiceMessage::RemoveSize(8));
    app.service_update(ServiceMessage::RemoveSize(80));
    assert_eq!(of(&app, &key).sizes.len(), 8);
    // the last size is not removed: a type has a size
    let mut lone = of(&app, &key);
    lone.id = "office.lone".into();
    lone.sizes.truncate(1);
    app.library.add_service_type(lone).unwrap();
    app.service_update(ServiceMessage::Pick("office.lone".into()));
    app.service_update(ServiceMessage::RemoveSize(0));
    assert!(of(&app, "office.lone").sizes.len() == 1 && app.service_view.refused.is_some());
    app.service_update(ServiceMessage::Remove);
    // the catalogue's own type is as it was; the copy is kept by its key through a save
    assert_eq!(app.library.service_type("pipe.copper"), Library::starter().service_type("pipe.copper"));
    let read = bim_library::ifcx::read(&bim_library::ifcx::file(&app.library, "test", "test", "2026-11-20T00:00:00Z")).expect("the library reads");
    assert_eq!(read.service_type(&key), app.library.service_type(&key));
    // typing in one field is one step to take back
    app.service_update(ServiceMessage::Pick(key.clone()));
    let typing = |field: Field| app.typing_of(&Message::Service(ServiceMessage::Typed(field, "1".into())));
    assert_eq!(typing(Field::Wall(2)), Some(crate::app::undo::Typing::Service(key.clone(), Field::Wall(2))));
    assert!(typing(Field::Wall(2)) != typing(Field::Wall(3)));
    // removed, the project has what it had
    app.service_update(ServiceMessage::Remove);
    assert_eq!((app.library.service_types.len(), app.service_view.picked.clone()), (before, None));
}

#[test]
fn an_insulation_has_a_name_of_its_own_until_the_field_is_empty() {
    let mut app = App::default();
    show(&mut app, Category::Covers);
    let id = "insulation.mineral-wool-30";
    let _ = app.update(Message::Service(ServiceMessage::PickCover(id.into())));
    let name = |app: &App, lang: Lang| app.library.cover_type(id).unwrap().name(&app.library.materials, lang);
    let by_rule = name(&app, Lang::Nl);
    let mut pane = crate::app::test_ui_of(iced::Size::new(360.0, 400.0), app.cover_pane(app.theme.palette(), Language::Dutch, &app.library, Shelf::Project));
    assert!(pane.find("Eigen naam").is_ok());
    drop(pane);
    for typed in ["Leiding", "Leidingschaal "] {
        let _ = app.update(Message::Service(ServiceMessage::Typed(Field::CoverName, typed.into())));
    }
    // (the space stays in the field, the type has the name without it)
    assert_eq!((name(&app, Lang::Nl).as_str(), name(&app, Lang::En).as_str(), app.service_view.draft.clone()), ("Leidingschaal", "Leidingschaal", Some((Field::CoverName, "Leidingschaal ".to_string()))));
    assert!(app.library.cover_type(id).unwrap().check(&app.library.materials).is_ok());
    // its name is kept with its thickness changed, and through a file
    let _ = app.update(Message::Service(ServiceMessage::Typed(Field::Cover, "35".into())));
    assert_eq!(name(&app, Lang::Nl), "Leidingschaal");
    let read = bim_library::ifcx::read(&bim_library::ifcx::file(&app.library, "test", "test", "2026-12-27T00:00:00Z")).expect("the library reads");
    assert_eq!(read.cover_type(id), app.library.cover_type(id));
    // typed in one go it is one step to take back; emptied, the rule names it again
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert_eq!(name(&app, Lang::Nl), by_rule);
    let _ = app.update(Message::Redo);
    assert_eq!(name(&app, Lang::Nl), "Leidingschaal");
    let _ = app.update(Message::Service(ServiceMessage::Typed(Field::CoverName, String::new())));
    assert_eq!((name(&app, Lang::Nl), app.library.cover_type(id).unwrap().names.clone()), (by_rule, None));
}

#[test]
fn a_size_goes_into_the_project_as_a_linear_type_and_types_are_taken_once() {
    let mut app = App::default();
    let pipes = app.library.linear_types_of(LinearRole::Pipe).count();
    let _ = app.update(Message::Service(ServiceMessage::Run(Shelf::General, "pipe.copper".into(), "22".into(), Lang::En)));
    let run = app.library.linear_type("pipe.copper.22").cloned().expect("the run's type");
    assert_eq!((run.role, run.profile.clone(), app.library.linear_types_of(LinearRole::Pipe).count()), (LinearRole::Pipe, ProfileShape::Chs { d: 0.022, t: 0.001 }, pipes + 1));
    assert_eq!((app.category(), app.profile_view.picked.as_deref()), (Category::Linear(LinearRole::Pipe), Some("pipe.copper.22")));
    // the same size again adds nothing; a size the type lacks is refused
    let _ = app.update(Message::Service(ServiceMessage::Run(Shelf::General, "pipe.copper".into(), "22".into(), Lang::En)));
    assert_eq!(app.library.linear_types_of(LinearRole::Pipe).count(), pipes + 1);
    let _ = app.update(Message::Service(ServiceMessage::Run(Shelf::General, "pipe.copper".into(), "23".into(), Lang::En)));
    assert!(app.service_view.refused.is_some() && app.library.linear_type("pipe.copper.23").is_none());
    // a type of another library comes with its material, once
    let mut other = Library::starter();
    other.add_material(bim_library::Material::new("duplex-steel", bim_library::material::Names::same("duplex"), bim_library::material::HatchKind::Steel, [200, 204, 210])).unwrap();
    let mut steel = other.service_type("pipe.steel-threaded").cloned().unwrap();
    (steel.id, steel.material) = ("office.pipe.stainless".into(), "duplex-steel".into());
    other.add_service_type(steel).unwrap();
    other.add_cover_type(CoverType::new("office.cover.stainless", Place::Insulation, "duplex-steel", 1.0)).unwrap();
    assert!(app.library.material("duplex-steel").is_none());
    assert_eq!(take(&mut app.library, &other, "office.pipe.stainless").as_deref(), Ok("office.pipe.stainless"));
    assert!(app.library.material("duplex-steel").is_some());
    assert!(take(&mut app.library, &other, "office.pipe.stainless").is_err() && take(&mut app.library, &other, "none").is_err());
    assert_eq!(take_cover(&mut app.library, &other, "office.cover.stainless").as_deref(), Ok("office.cover.stainless"));
    assert!(take_cover(&mut app.library, &other, "office.cover.stainless").is_err());
    // a cover of the project: copied, its thickness typed, removed
    show(&mut app, Category::Covers);
    let covers = app.library.cover_types.len();
    app.service_update(ServiceMessage::PickCover("insulation.mineral-wool-30".into()));
    app.service_update(ServiceMessage::Copy);
    let key = app.service_view.cover.clone().expect("the copy is picked");
    app.service_update(ServiceMessage::Typed(Field::Cover, "35".into()));
    let made = app.library.cover_type(&key).cloned().expect("the copy");
    assert_eq!((key.as_str(), made.thickness, made.name(&app.library.materials, Lang::En)), ("project.cover.1", 0.035, "Insulation mineral wool 35 mm".to_string()));
    app.service_update(ServiceMessage::Typed(Field::Cover, "0".into()));
    assert!(app.library.cover_type(&key).is_some_and(|c| c.thickness == 0.035) && app.service_view.refused.is_some());
    app.service_update(ServiceMessage::Remove);
    assert_eq!((app.library.cover_types.len(), app.service_view.cover.clone()), (covers, None));
    // the levels list the service types
    let at = suite_library::objects::at_level(&app.library, bim_library::lod::Lod::L300, Lang::En, Language::English);
    assert!(at.iter().any(|(name, group, category)| name == "Copper tube" && *group == "pipes" && *category == Category::Services(Carrier::Pipe)));
}
