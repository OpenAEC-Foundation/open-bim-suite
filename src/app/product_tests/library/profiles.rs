#![allow(dead_code)]
use suite_library::profiles::*;
use crate::app::ext::*;
use suite_library::{LibrariesMessage, Shelf, Source};
use crate::app::{App, Message};
use bim_library::profile::{steel_profiles};
use bim_library::{Lang, LinearRole, ProfileShape, Series, SteelProfile};
use openaec_ui::Language;

use suite_library::Country;


#[test]
fn a_free_shape_is_edited_by_its_corners() {
    let mut app = App::default();
    let _ = app.profile_update(ProfileMessage::Add);
    let id = app.profile_view.picked.clone().unwrap();
    let shape = |app: &App| app.library.linear_type(&id).unwrap().profile.clone();
    let _ = app.profile_update(ProfileMessage::Free);
    let corners = |app: &App| {
        let ProfileShape::Polygon { outer, holes } = shape(app) else { panic!("a free shape") };
        (outer.len(), holes.len())
    };
    assert_eq!(corners(&app), (4, 0));
    // a corner more on the foot, dragged down 100 mm: the shape is that much deeper
    let _ = app.profile_update(ProfileMessage::Corner { ring: 0, at: 1, new: true, to: [0.0, -0.2] });
    assert_eq!(app.profile_view.refused, None);
    assert_eq!(corners(&app).0, 5);
    assert!((shape(&app).size().y - 0.3).abs() < 1e-9);
    assert_eq!(app.profile_view.corner, Some((0, 1)));
    // its place typed, from the lower left
    let _ = app.profile_update(ProfileMessage::Typed(0, "50".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    let ProfileShape::Polygon { outer, .. } = shape(&app) else { panic!() };
    assert!((outer[1][0] + 0.05).abs() < 1e-9, "{outer:?}");
    // an opening, then the corner gone again
    let _ = app.profile_update(ProfileMessage::AddOpening);
    assert_eq!(corners(&app), (5, 1));
    let _ = app.profile_update(ProfileMessage::RemoveCorner);
    assert_eq!(corners(&app), (4, 1));
    // sides that would cross are refused, and the shape stays
    let kept = shape(&app);
    let _ = app.profile_update(ProfileMessage::Corner { ring: 0, at: 0, new: false, to: [0.3, 0.02] });
    assert!(app.profile_view.refused.is_some());
    assert_eq!(shape(&app), kept);
    // and back to a profile with sizes
    let _ = app.profile_update(ProfileMessage::Definition("IfcIShapeProfileDef"));
    assert!(matches!(shape(&app), ProfileShape::I { .. }));
}

#[test]
fn a_profile_is_set_by_the_attributes_of_its_ifc_definition() {
    let mut app = App::default();
    let columns = app.library.linear_types_of(LinearRole::Column).count();
    // a column more: a rectangle to start with, picked to be edited
    let _ = app.profile_update(ProfileMessage::Add);
    let id = app.profile_view.picked.clone().expect("the new type is picked");
    let profile = |app: &App| app.library.linear_type(&id).unwrap().profile.clone();
    assert_eq!(app.library.linear_types_of(LinearRole::Column).count(), columns + 1);
    assert_eq!(profile(&app).ifc(), ("IfcRectangleProfileDef", vec![("XDim", 0.2), ("YDim", 0.2)]));
    // an attribute is typed in millimetres and taken at Enter
    let _ = app.profile_update(ProfileMessage::Typed(1, "450".into()));
    assert_eq!(profile(&app), ProfileShape::Rectangle { width: 0.2, depth: 0.2 }, "not before Enter");
    let _ = app.profile_update(ProfileMessage::Done);
    assert_eq!(profile(&app), ProfileShape::Rectangle { width: 0.2, depth: 0.45 });
    // another definition starts about as large; IFC has an I shape's width before its depth,
    // and a slope is typed in degrees
    let _ = app.profile_update(ProfileMessage::Definition("IfcIShapeProfileDef"));
    let ProfileShape::I { h, b, tw, .. } = profile(&app) else { panic!("an I shape") };
    assert_eq!((h, b), (0.45, 0.2));
    assert!(tw > 0.0);
    let _ = app.profile_update(ProfileMessage::Typed(1, "500".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    let _ = app.profile_update(ProfileMessage::Typed(5, "2,5".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    assert_eq!(app.profile_view.refused, None);
    assert!(matches!(profile(&app), ProfileShape::I { h, slope, .. } if h == 0.5 && (slope.to_degrees() - 2.5).abs() < 1e-9));
    // a circle is typed by its radius, as IFC has it
    let _ = app.profile_update(ProfileMessage::Definition("IfcCircleProfileDef"));
    let _ = app.profile_update(ProfileMessage::Typed(0, "150".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    assert_eq!(profile(&app), ProfileShape::Circle { diameter: 0.3 });
    // its role (and so its IFC class), its material and a name of its own
    let _ = app.profile_update(ProfileMessage::Role(LinearRole::Pile));
    let _ = app.profile_update(ProfileMessage::Material("concrete".into()));
    let t = app.library.linear_type(&id).unwrap();
    assert_eq!((t.role, t.role.ifc().1, t.material.as_str()), (LinearRole::Pile, "IfcPileType", "concrete"));
    assert_eq!(app.profile_view.shown(), LinearRole::Pile, "the page follows it to its role");
    let _ = app.profile_update(ProfileMessage::Named("Prefab paal 300".into()));
    assert_eq!(app.library.linear_name(&id, Lang::En).as_deref(), Some("Prefab paal 300"));
    // what does not check is refused: a radius of nothing, no number, a material the
    // library lacks
    let _ = app.profile_update(ProfileMessage::Typed(0, "0".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    assert!(app.profile_view.refused.is_some() && app.profile_view.draft.is_some());
    let _ = app.profile_update(ProfileMessage::Typed(0, "rond".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    let _ = app.profile_update(ProfileMessage::Material("unobtainium".into()));
    let t = app.library.linear_type(&id).unwrap();
    assert_eq!((&t.profile, t.material.as_str()), (&ProfileShape::Circle { diameter: 0.3 }, "concrete"));
    // a copy to change, and the copy gone again
    let _ = app.profile_update(ProfileMessage::Duplicate);
    let copy = app.profile_view.picked.clone().unwrap();
    assert_ne!(copy, id);
    let _ = app.profile_update(ProfileMessage::Remove);
    assert!(app.library.linear_type(&copy).is_none() && app.library.linear_type(&id).is_some());
}

#[test]
fn a_profile_of_the_steel_table_is_found_and_taken() {
    let mut app = App::default();
    // found by what is typed, a space more or less, and by series
    let names = |found: Vec<&'static SteelProfile>| found.iter().take(3).map(|s| s.designation.as_str()).collect::<Vec<_>>();
    assert_eq!(names(found_steel("hea2", None)), ["HEA 200", "HEA 220", "HEA 240"]);
    assert_eq!(found_steel(" ", None).len(), steel_profiles().len());
    let angles = found_steel("", Some("L"));
    assert!(angles.iter().any(|s| s.series == Series::LEqual) && angles.iter().any(|s| s.series == Series::LUnequal) && angles.iter().all(|s| s.series.name() == "L"));
    assert_eq!(names(found_steel("30", Some("HEB"))), ["HEB 300"]);
    // clicked with a type picked: that type takes it: its shape, its designation, steel
    let _ = app.profile_update(ProfileMessage::Add);
    let id = app.profile_view.picked.clone().unwrap();
    let _ = app.profile_update(ProfileMessage::Steel("HEA 200".into()));
    let t = app.library.linear_type(&id).unwrap().clone();
    assert_eq!((t.designation.as_deref(), t.material.as_str(), t.profile.ifc().0), (Some("HEA 200"), "steel", "IfcIShapeProfileDef"));
    assert_eq!(app.library.linear_name(&id, Lang::En).as_deref(), Some("HEA 200"));
    // changed, it is no profile of the table any more
    let _ = app.profile_update(ProfileMessage::Typed(2, "9".into()));
    let _ = app.profile_update(ProfileMessage::Done);
    assert_eq!(app.library.linear_type(&id).unwrap().designation, None);
    // clicked with none picked: a type of the role shown is made of it
    let _ = app.profile_update(ProfileMessage::Open(LinearRole::Member));
    let _ = app.profile_update(ProfileMessage::Steel("L 80x80x8".into()));
    let made = app.profile_view.picked.clone().expect("the new type is picked");
    assert_eq!(app.library.linear_type(&made).map(|t| (t.role, t.designation.as_deref())), Some((LinearRole::Member, Some("L 80x80x8"))));
    // from a search: a beam of it in the project, once, on the project's page
    let beams = app.library.linear_types_of(LinearRole::Beam).count();
    let _ = app.libraries_update(LibrariesMessage::Search("IPE 300".into()));
    let _ = app.profile_update(ProfileMessage::FromSteel("IPE 300".into()));
    let beam = app.profile_view.picked.clone().unwrap();
    assert_eq!(app.library.linear_type(&beam).map(|t| (t.role, t.designation.as_deref())), Some((LinearRole::Beam, Some("IPE 300"))));
    assert_eq!((app.libraries.source, app.libraries.query.as_str(), app.profile_view.shown()), (Source::Project, "", LinearRole::Beam));
    let _ = app.profile_update(ProfileMessage::FromSteel("IPE 300".into()));
    assert_eq!((app.library.linear_types_of(LinearRole::Beam).count(), app.profile_view.picked.clone()), (beams + 1, Some(beam)));
    // a project without steel gets the general library's
    app.library.materials.retain(|m| m.key != "steel");
    let _ = app.profile_update(ProfileMessage::FromSteel("HEB 300".into()));
    assert!(app.library.material("steel").is_some() && app.profile_view.refused.is_none());
}

#[test]
fn a_type_of_another_library_is_edited_as_a_copy_and_one_editor_shows_at_a_time() {
    let mut app = App::default();
    // a type of the Dutch template: a copy in the project, with its material
    let template = bim_library::inb::library().linear_types[0].clone();
    let _ = app.libraries_update(LibrariesMessage::Search(template.name.clone().unwrap_or_default()));
    let _ = app.profile_update(ProfileMessage::Copy(Shelf::Netherlands, template.id.clone()));
    let id = app.profile_view.picked.clone().expect("the copy is picked");
    let copied = app.library.linear_type(&id).unwrap();
    assert_eq!((&copied.profile, &copied.name, copied.role), (&template.profile, &template.name, template.role));
    assert_eq!(copied.check(&app.library.materials), Ok(()));
    assert_eq!((app.libraries.source, app.libraries.query.as_str(), app.profile_view.shown()), (Source::Project, "", template.role));
    // the right pane edits what was picked last: a build-up, or a linear type
    let wall = app.library.buildups[0].id.clone();
    let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(wall.clone()));
    assert_eq!((app.buildup_view.picked.clone(), app.profile_view.picked.clone()), (Some(wall), None));
    let _ = app.profile_update(ProfileMessage::Pick(id.clone()));
    assert_eq!((app.buildup_view.picked.clone(), app.profile_view.picked.clone()), (None, Some(id)));
}

#[test]
fn the_project_page_lists_types_and_steel_profiles_and_the_pane_edits_the_picked_type() {
    let mut app = App::default();
    let l = Language::English;
    let page = iced::Size::new(1200.0, 1600.0);
    // the project's columns, a tile each with its profile and its IFC definition
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    let _ = app.profile_update(ProfileMessage::Open(LinearRole::Column));
    {
        let mut types = crate::app::test_ui_of(page, app.libraries_page(app.theme.palette(), l));
        assert!(types.find("Columns").is_ok() && types.find("+ Linear type").is_ok() && types.find("Concrete 300x300").is_ok() && types.find("IfcCircleProfileDef").is_ok());
    }
    // the steel table of another library is looked at; the project's makes types
    let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
    {
        let mut table = crate::app::test_ui_of(page, app.steel_table(app.theme.palette(), l));
        assert!(table.find("IPE 80").is_ok() && table.find("Click a profile to look at it.").is_ok());
    }
    let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
    {
        let mut table = crate::app::test_ui_of(page, app.steel_table(app.theme.palette(), l));
        assert!(table.find("IPE 80").is_ok() && table.find("HEB").is_ok() && table.find("Click a profile to make a linear type of it.").is_ok());
    }
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 800.0), app.profile_pane(app.theme.palette(), l));
        assert!(pane.find("Pick a linear type on the page to edit its profile.").is_ok());
    }
    let id = app.library.linear_types_of(LinearRole::Column).next().unwrap().id.clone();
    let _ = app.profile_update(ProfileMessage::Pick(id));
    let _ = app.profile_update(ProfileMessage::Find("ipe 3".into()));
    {
        let mut table = crate::app::test_ui_of(page, app.steel_table(app.theme.palette(), l));
        assert!(table.find("IPE 300").is_ok() && table.find("IPE 330").is_ok() && table.find("IPE 80").is_err(), "the steel table as it is searched");
        assert!(table.find("Click a profile: the picked linear type takes it.").is_ok());
    }
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 800.0), app.profile_pane(app.theme.palette(), l));
    assert!(pane.find("IfcColumnType · COLUMN").is_ok() && pane.find("XDim").is_ok() && pane.find("YDim").is_ok() && pane.find("Own name").is_ok());
}

#[test]
fn a_linear_type_says_what_a_delivery_asks_in_its_editor() {
    let mut app = App::default();
    let id = app.library.linear_types.iter().find(|t| t.role == LinearRole::Beam).unwrap().id.clone();
    let _ = app.profile_update(ProfileMessage::Pick(id.clone()));
    let of = |app: &App| app.library.linear_type(&id).unwrap().clone();
    assert_eq!((of(&app).load_bearing(), of(&app).delivery.is_empty()), (Some(true), true));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), app.profile_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Loadbearing").is_ok() && pane.find("External").is_ok() && pane.find("Fire rating").is_ok());
    }
    let _ = app.profile_update(ProfileMessage::Bearing(Some(false)));
    let _ = app.profile_update(ProfileMessage::External(Some(true)));
    let _ = app.profile_update(ProfileMessage::FireRating(" R 60 ".into()));
    let beam = of(&app);
    assert_eq!((beam.load_bearing(), beam.is_external(), beam.delivery.fire_rating.as_deref()), (Some(false), true, Some("R 60")));
    let _ = app.profile_update(ProfileMessage::Bearing(None));
    let _ = app.profile_update(ProfileMessage::External(None));
    let _ = app.profile_update(ProfileMessage::FireRating("".into()));
    assert!(of(&app).delivery.is_empty());
}

#[test]
fn what_a_member_does_names_its_type_and_is_one_step() {
    use bim_library::MemberKind;
    let mut app = App::default();
    let _ = app.update(Message::Profile(ProfileMessage::Open(LinearRole::Member)));
    let _ = app.update(Message::Profile(ProfileMessage::Add));
    let id = app.profile_view.picked.clone().expect("the new member is picked");
    let before = app.library.linear_name(&id, Lang::En).unwrap();
    let _ = app.update(Message::Profile(ProfileMessage::MemberKind(Some(MemberKind::Rafter))));
    assert!(app.library.linear_name(&id, Lang::En).unwrap().starts_with("Rafter "));
    assert_eq!(app.library.linear_type(&id).unwrap().ifc().2, "RAFTER");
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), suite_library::profiles::ProfilesExt::profile_pane(&app, app.theme.palette(), Language::English));
        assert!(pane.find("Kind of member").is_ok());
    }
    let _ = app.update(Message::Undo);
    assert_eq!((app.library.linear_type(&id).unwrap().member, app.library.linear_name(&id, Lang::En).unwrap()), (None, before));
}
