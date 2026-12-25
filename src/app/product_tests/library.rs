#![allow(dead_code)]
//! Tests of the library crate that drive `update` or the views, so they run here.

pub mod buildups {
    #![allow(dead_code)]
    use suite_library::buildups::*;
    use crate::app::ext::*;
    use suite_library::Shelf;
    use crate::app::{App};
    use bim_library::{Layer, Role};
    use openaec_ui::Language;

    use suite_library::Source;


    use bim_library::Lang;

    #[test]
    fn a_build_up_is_edited_layer_by_layer() {
        let mut app = App::default();
        let walls = app.library.buildups_of(Role::Wall).count();
        // a wall more: one layer, picked to be edited
        let _ = app.buildup_update(BuildUpMessage::Add);
        let id = app.buildup_view.picked.clone().expect("the new build-up is picked");
        assert_eq!((app.library.buildups_of(Role::Wall).count(), app.library.buildup(&id).map(|b| b.layers.len())), (walls + 1, Some(1)));
        // its layer: a material and a thickness typed in millimetres, taken at Enter
        let _ = app.buildup_update(BuildUpMessage::Material(0, "brick".into()));
        let _ = app.buildup_update(BuildUpMessage::Typed(0, "10".into()));
        assert_eq!(app.library.buildup(&id).unwrap().layers[0].thickness, 0.1, "not before Enter");
        let _ = app.buildup_update(BuildUpMessage::Typed(0, "102,5".into()));
        let _ = app.buildup_update(BuildUpMessage::Done);
        assert_eq!(app.library.buildup(&id).unwrap().layers[0], Layer::new("brick", 0.1025));
        // layers more, each like the one before it, then changed and moved
        let _ = app.buildup_update(BuildUpMessage::AddLayer(0));
        let _ = app.buildup_update(BuildUpMessage::AddLayer(1));
        let _ = app.buildup_update(BuildUpMessage::Material(2, "concrete".into()));
        let _ = app.buildup_update(BuildUpMessage::Move(2, true));
        let _ = app.buildup_update(BuildUpMessage::Move(0, true));
        let materials: Vec<&str> = app.library.buildup(&id).unwrap().layers.iter().map(|l| l.material.as_str()).collect();
        assert_eq!(materials, ["brick", "concrete", "brick"]);
        // its name follows its layers, until it is given one of its own
        let rule = app.library.name(&id, Lang::En).unwrap();
        assert!(rule.to_lowercase().contains("concrete") && rule.ends_with("307.5"), "{rule}");
        let _ = app.buildup_update(BuildUpMessage::Named("Gevel type A".into()));
        assert_eq!(app.library.name(&id, Lang::En).as_deref(), Some("Gevel type A"));
        let _ = app.buildup_update(BuildUpMessage::Named(" ".into()));
        assert_eq!(app.library.name(&id, Lang::En), Some(rule));
        // what does not check is refused: a thickness of nothing, a material the library lacks,
        // the last layer taken away
        let _ = app.buildup_update(BuildUpMessage::Typed(1, "0".into()));
        let _ = app.buildup_update(BuildUpMessage::Done);
        assert!(app.buildup_view.refused.is_some() && app.buildup_view.draft.is_some());
        let _ = app.buildup_update(BuildUpMessage::Material(1, "unobtainium".into()));
        assert_eq!(app.library.buildup(&id).unwrap().layers[1].material, "concrete");
        let _ = app.buildup_update(BuildUpMessage::RemoveLayer(2));
        let _ = app.buildup_update(BuildUpMessage::RemoveLayer(1));
        let _ = app.buildup_update(BuildUpMessage::RemoveLayer(0));
        assert_eq!(app.library.buildup(&id).unwrap().layers.len(), 1, "its last layer stays");
        // a copy to change, and the build-up gone again
        let _ = app.buildup_update(BuildUpMessage::Duplicate);
        let copy = app.buildup_view.picked.clone().unwrap();
        assert_ne!(copy, id);
        assert_eq!(app.library.buildup(&copy).unwrap().layers, app.library.buildup(&id).unwrap().layers);
        let _ = app.buildup_update(BuildUpMessage::Remove);
        assert!(app.library.buildup(&copy).is_none() && app.buildup_view.picked.is_none());
    }

    #[test]
    fn a_build_up_of_another_library_is_edited_as_a_copy_in_the_project() {
        let mut app = App::default();
        let inb = bim_library::inb::library();
        let template = inb.buildups_of(Role::Floor).next().expect("a floor of the template").clone();
        let floors = app.library.buildups_of(Role::Floor).count();
        let _ = app.libraries_update(suite_library::LibrariesMessage::Search("anhydriet".into()));
        let _ = app.buildup_update(BuildUpMessage::Copy(Shelf::Netherlands, template.id.clone()));
        let id = app.buildup_view.picked.clone().expect("the copy is picked");
        let copy = app.library.buildup(&id).unwrap();
        assert_eq!((copy.role, &copy.layers, &copy.name), (Role::Floor, &template.layers, &template.name));
        assert_eq!(app.library.buildups_of(Role::Floor).count(), floors + 1);
        // every material its layers need came with it, and it shows on the project's page
        assert_eq!(copy.check(&app.library.materials), Ok(()));
        assert_eq!((app.libraries.source, app.libraries.query.as_str(), app.buildup_view.shown()), (Source::Project, "", Role::Floor));
        // the template's own stays as it was
        assert_eq!(bim_library::inb::library().buildup(&template.id), Some(&template));
    }

    #[test]
    fn the_project_page_lists_the_build_ups_and_the_pane_edits_the_picked_one() {
        let mut app = App::default();
        let _ = app.libraries_update(suite_library::LibrariesMessage::Source(Source::Project));
        let _ = app.buildup_update(BuildUpMessage::Open(Role::Floor));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), Language::English));
            assert!(page.find("Floors").is_ok() && page.find("+ Build-up").is_ok() && page.find("Concrete 200").is_ok());
        }
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.buildup_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Pick a wall, floor, roof or ceiling on the page to edit its build-up.").is_ok());
        }
        let id = app.library.buildups_of(Role::Floor).next().unwrap().id.clone();
        let _ = app.buildup_update(BuildUpMessage::Pick(id));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.buildup_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Top side up").is_ok() && pane.find("Duplicate").is_ok() && pane.find("Own name").is_ok());
    }

    #[test]
    fn a_build_up_says_what_a_delivery_asks_and_the_pane_what_is_missing() {
        let mut app = App::default();
        let id = app.library.buildups_of(Role::Wall).next().unwrap().id.clone();
        let _ = app.buildup_update(BuildUpMessage::Pick(id.clone()));
        let of = |app: &App| app.library.buildup(&id).unwrap().clone();
        let lacks = |app: &App| of(app).missing(&app.library.materials).len();
        let before = lacks(&app);
        assert!(before >= 2, "a starter wall has no fire rating and no code of four digits");
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.buildup_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Loadbearing").is_ok() && pane.find("External").is_ok() && pane.find("Fire rating").is_ok());
        }
        let _ = app.buildup_update(BuildUpMessage::Bearing(Some(true)));
        let _ = app.buildup_update(BuildUpMessage::External(Some(false)));
        let _ = app.buildup_update(BuildUpMessage::FireRating(" REI 60 ".into()));
        let wall = of(&app);
        assert_eq!((wall.delivery.load_bearing, wall.delivery.is_external, wall.delivery.fire_rating.as_deref()), (Some(true), Some(false), Some("REI 60")));
        assert!(!wall.is_external(&app.library.materials) && lacks(&app) < before);
        // back to its code, and no rating
        let _ = app.buildup_update(BuildUpMessage::Bearing(None));
        let _ = app.buildup_update(BuildUpMessage::External(None));
        let _ = app.buildup_update(BuildUpMessage::FireRating("  ".into()));
        assert!(of(&app).delivery.is_empty());
        assert_eq!(lacks(&app), before);
    }
}

pub mod codes {
    #![allow(dead_code)]
    use suite_library::codes::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use bim_library::{Lang};
    use openaec_ui::Language;



    #[test]
    fn a_code_is_added_changed_and_removed_with_its_types() {
        let mut app = App::default();
        let codes = app.library.codes.len();
        // a code more under the internal walls, named as they are, picked to be edited
        let _ = app.code_update(CodeMessage::Pick("22".into()));
        let _ = app.code_update(CodeMessage::Add);
        assert_eq!((app.library.codes.len(), app.code_view.picked.as_deref()), (codes + 1, Some("22.1")));
        assert_eq!(app.library.code_name("22.1", Lang::Nl).as_deref(), Some("binnenwanden"));
        let _ = app.code_update(CodeMessage::Named(Lang::Nl, "binnenwanden, niet constructief".into()));
        assert_eq!(app.library.code_name("22.1", Lang::Nl).as_deref(), Some("binnenwanden, niet constructief"));
        // two partitions take it: one code, many types
        for id in ["wall.metal-stud-75", "wall.sand-lime-100"] {
            let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(id.into()));
            let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Coded(Some("22.1".into())));
        }
        assert_eq!(app.library.coded("22.1", false), ["wall.sand-lime-100", "wall.metal-stud-75"].iter().rev().copied().collect::<Vec<_>>());
        assert_eq!(type_names(&app.library, "22.1", Lang::En).len(), 2);
        // the code typed anew takes its types with it; what is no code is refused
        let _ = app.code_update(CodeMessage::Pick("22.1".into()));
        let _ = app.code_update(CodeMessage::Typed("wand".into()));
        let _ = app.code_update(CodeMessage::Done);
        assert!(app.code_view.refused.is_some() && app.library.code("22.1").is_some());
        let _ = app.code_update(CodeMessage::Typed("22.11".into()));
        let _ = app.code_update(CodeMessage::Done);
        assert_eq!((app.code_view.picked.as_deref(), app.library.code("22.1").is_some(), app.library.coded("22.11", false).len()), (Some("22.11"), false, 2));
        assert_eq!(app.library.buildup("wall.metal-stud-75").unwrap().code.as_deref(), Some("22.11"));
        // a code types have is not removed; once they have the rule's again, it is
        let _ = app.code_update(CodeMessage::Remove);
        assert!(app.library.code("22.11").is_some() && app.code_view.in_use == Some(2));
        for id in ["wall.metal-stud-75", "wall.sand-lime-100"] {
            let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(id.into()));
            let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Coded(None));
        }
        let _ = app.code_update(CodeMessage::Pick("22.11".into()));
        let _ = app.code_update(CodeMessage::Remove);
        assert_eq!((app.library.codes.len(), app.code_view.picked.clone()), (codes, None));
        // a group every wall has by rule stays
        let _ = app.code_update(CodeMessage::Pick("21".into()));
        let _ = app.code_update(CodeMessage::Remove);
        assert!(app.library.code("21").is_some());
    }

    #[test]
    fn the_pane_edits_the_picked_code() {
        let mut app = App::default();
        let _ = app.code_update(CodeMessage::Pick("21".into()));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.code_pane(app.theme.palette(), Language::English));
        let types = app.library.coded("21", false).len();
        assert!(types > 3);
        assert!(pane.find("21 · external walls").is_ok(), "the pane names the code");
        assert!(pane.find(format!("Types with this code: {types}").as_str()).is_ok() && pane.find("+ Code under it").is_ok(), "the pane counts its types");
    }
}

pub mod connections {
    #![allow(dead_code)]
    use suite_library::connections::*;
    use crate::app::ext::*;
    use suite_library::{Shelf};
    use crate::app::{App, Message};
    use bim_core::join::{EndPlate, FinPlate};
    use bim_core::ConnectionKind;
    use bim_library::connection::{Between, ConnectionType, Family, Recipe};
    use bim_library::{Lang, Library};
    use openaec_ui::Language;


    use bim_core::{ConnectionDef, LinearDef, ProfileDef, Shape};

    use glam::DVec3;

    fn kind_recipe(plate: FinPlate) -> Recipe {
        recipe(&ConnectionKind::FinPlate(plate)).expect("a recipe")
    }

    #[test]
    fn the_library_shows_its_connections_by_family_and_the_pane_the_picked_one() {
        let mut app = App::default();
        let p = app.theme.palette();
        let l = Language::English;
        let per: Vec<usize> = Family::ALL.iter().map(|family| app.connection_tiles(p, l, &app.library, *family).len()).collect();
        assert_eq!(per, [26, 2, 0, 1, 0, 4, 0, 13]);
        app.connection_update(ConnectionMessage::Pick("steel.fin-plate.m20-3".into()));
        // of another library: its sizes, and the way to take it
        let other = Library::starter();
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.connection_pane(p, l, &other, Shelf::General));
        for shown in ["Fin plate 10 mm, 3 × M20", "steel · two members", "steel.fin-plate.m20-3", "Edge distance", "3 × M20", "350 · with its interfaces to other elements", "28 · main structure", "Take into the project"] {
            assert!(pane.find(shown).is_ok(), "{shown}");
        }
        // of the project: its sizes to type
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.connection_pane(p, l, &app.library, Shelf::Project));
        for shown in ["Plate thickness (mm)", "Gap to the face (mm)", "Number of bolts", "Copy", "Remove", "The sizes are a start to change, not a checked structural design."] {
            assert!(pane.find(shown).is_ok(), "{shown}");
        }
    }

    #[test]
    fn a_type_is_made_from_an_existing_one_and_its_sizes_typed() {
        let mut app = App::default();
        let before = app.library.connection_types.len();
        app.connection_update(ConnectionMessage::Pick("steel.fin-plate.m20-3".into()));
        app.connection_update(ConnectionMessage::Copy);
        let key = app.connection_view.picked.clone().expect("the copy is picked");
        let at = |app: &App, id: &str| app.library.connection_types.iter().position(|c| c.id == id).expect("there");
        assert_eq!((key.as_str(), app.library.connection_types.len(), at(&app, &key)), ("project.connection.1", before + 1, at(&app, "steel.fin-plate.m20-3") + 1));
        let of = |app: &App, id: &str| app.library.connection_type(id).cloned().expect("the type");
        // its sizes typed in millimetres; its name follows by rule
        app.connection_update(ConnectionMessage::Typed(Field::Thickness, "12".into()));
        app.connection_update(ConnectionMessage::Typed(Field::Rows, "4".into()));
        app.connection_update(ConnectionMessage::Typed(Field::Margin, "45,5".into()));
        assert_eq!(of(&app, &key).recipe, Recipe::FinPlate { thickness: 0.012, gap: 0.01, edge: 0.0455, bolt: 0.02, hole: 0.022, rows: 4 });
        assert_eq!((of(&app, &key).name(Lang::En), app.connection_view.draft.clone()), ("Fin plate 12 mm, 4 × M20".to_string(), None));
        // what is no plate stays in the field; the type keeps what it had
        app.connection_update(ConnectionMessage::Typed(Field::Hole, "18".into()));
        assert!(of(&app, &key).recipe == Recipe::FinPlate { thickness: 0.012, gap: 0.01, edge: 0.0455, bolt: 0.02, hole: 0.022, rows: 4 } && app.connection_view.refused.is_some());
        assert_eq!(app.connection_view.draft, Some((Field::Hole, "18".into())));
        app.connection_update(ConnectionMessage::Typed(Field::Rows, "vier".into()));
        assert_eq!((app.connection_view.draft.clone(), app.connection_view.refused.clone()), (Some((Field::Rows, "vier".into())), None), "no number");
        app.connection_update(ConnectionMessage::Typed(Field::Hole, "24".into()));
        assert_eq!((app.connection_view.draft.clone(), app.connection_view.refused.clone()), (None, None));
        // the catalogue's own type is as it was; the copy is kept by its key through a save
        assert_eq!(of(&app, "steel.fin-plate.m20-3").recipe, kind_recipe(FinPlate::default()));
        let read = bim_library::ifcx::read(&bim_library::ifcx::file(&app.library, "test", "test", "2026-11-20T00:00:00Z")).expect("the library reads");
        assert_eq!(read.connection_type(&key), app.library.connection_type(&key));
        // typing in one field is one step to take back
        let typing = |field: Field| app.typing_of(&Message::Connection(ConnectionMessage::Typed(field, "1".into())));
        assert_eq!(typing(Field::Bolt), Some(crate::app::undo::Typing::Connection(key.clone(), Field::Bolt)));
        assert!(typing(Field::Bolt) != typing(Field::Hole));
        // a type of another library is taken once; removed, the project has what it had
        let mut other = Library::starter();
        other.add_connection_type(ConnectionType::new("office.timber.butt", Family::Timber, Between::Members, Recipe::Butt)).unwrap();
        assert_eq!(take(&mut app.library, &other, "office.timber.butt").as_deref(), Ok("office.timber.butt"));
        assert!(take(&mut app.library, &other, "office.timber.butt").is_err() && take(&mut app.library, &other, "none").is_err());
        for id in ["office.timber.butt", key.as_str()] {
            app.connection_update(ConnectionMessage::Pick(id.into()));
            app.connection_update(ConnectionMessage::Remove);
        }
        assert_eq!((app.library.connection_types.len(), app.connection_view.picked.clone()), (before, None));
    }

    #[test]
    fn a_join_takes_its_type_from_the_library() {
        let mut app = App::default();
        let member = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0 });
        let column = app.add_element("Column", None, member(DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0))).unwrap();
        let beam = app.add_element("Beam", None, member(DVec3::new(0.0, 0.0, 2.5), DVec3::new(4.0, 0.0, 2.5))).unwrap();
        let existing = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if [c.primary, c.secondary].contains(&beam))).map(|e| e.id);
        let joint = existing.unwrap_or_else(|| app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, beam))).unwrap());
        let kind_now = |app: &App| match &app.modeller.model.get(joint).expect("the join").shape {
            Shape::Connection(c) => c.kind,
            _ => panic!("no join"),
        };
        app.select_modelled(joint);
        // a fin plate of the catalogue by its key, then another of the same kind with other sizes
        let _ = app.update(Message::JoinType("steel.fin-plate.m20-3".into()));
        assert_eq!(kind_now(&app), ConnectionKind::FinPlate(FinPlate::default()));
        let _ = app.update(Message::JoinType("steel.fin-plate.m16-2".into()));
        assert_eq!(kind_now(&app), ConnectionKind::FinPlate(FinPlate { thickness: 0.008, gap: 0.01, edge: 0.032, bolt: 0.016, hole: 0.018, rows: 2, weld: FinPlate::default().weld }));
        assert_eq!(type_of(&app.library, &kind_now(&app)).map(|t| t.id.as_str()), Some("steel.fin-plate.m16-2"));
        // a plate the kernel cannot make on these members (five M24 bolts on a 300 mm beam) is refused: the join stays
        let _ = app.update(Message::JoinType("steel.fin-plate.m24-5".into()));
        assert_eq!(type_of(&app.library, &kind_now(&app)).map(|t| t.id.as_str()), Some("steel.fin-plate.m16-2"));
        let _ = app.update(Message::JoinType("steel.end-plate.m20-2x2".into()));
        assert_eq!(kind_now(&app), ConnectionKind::EndPlate(EndPlate::default()));
        // a type whose stiffness is known makes the join semi-rigid, one of another kind takes
        // that back; typed on the join itself it is its own, and nothing typed is not known
        let stiffness = |app: &App| match &app.modeller.model.get(joint).expect("the join").shape {
            Shape::Connection(c) => (c.stiffness, c.fixity()),
            _ => panic!("no join"),
        };
        app.connection_update(ConnectionMessage::Pick("steel.end-plate.m20-2x2".into()));
        app.connection_update(ConnectionMessage::Typed(Field::Stiffness, "0".into()));
        assert!(app.connection_view.refused.is_some());
        app.connection_update(ConnectionMessage::Typed(Field::Stiffness, "25000".into()));
        assert_eq!(app.library.connection_type("steel.end-plate.m20-2x2").and_then(|t| t.stiffness), Some(25_000.0));
        app.keep_model_history();
        let _ = app.update(Message::JoinType("steel.end-plate.m20-2x2".into()));
        assert_eq!(stiffness(&app), (Some(25_000.0), Some(bim_core::Fixity::SemiRigid)));
        let _ = app.update(Message::Undo);
        assert_eq!(stiffness(&app), (None, Some(bim_core::Fixity::Rigid)));
        app.select_modelled(joint);
        let field = suite_modeller::element_props::ElementField::Stiffness;
        let _ = app.update(Message::ElementField(field, "18000".into()));
        assert_eq!(stiffness(&app), (Some(18_000.0), Some(bim_core::Fixity::SemiRigid)));
        let _ = app.update(Message::ElementField(field, "".into()));
        assert_eq!(stiffness(&app), (None, Some(bim_core::Fixity::Rigid)));
        // a key the library lacks, and a cut's type on a join of members, change nothing
        let _ = app.update(Message::JoinType("steel.no-such".into()));
        let _ = app.update(Message::JoinType("services.penetration".into()));
        assert_eq!(kind_now(&app), ConnectionKind::EndPlate(EndPlate::default()));
        // the join's properties have the picker (what a pick list shows is not text a test finds)
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 200.0), app.join_type_picker(app.theme.palette(), Language::English, &ConnectionDef::new(kind_now(&app), column, beam)));
        assert!(pane.find("Type of the library").is_ok());
    }

    #[test]
    fn the_picker_shows_the_types_that_fit_in_pictures_and_jt_gives_the_last_used() {
        use suite_modeller::keys::ModelKey;
        let mut app = App::default();
        app.library.connection_types.iter_mut().find(|t| t.id == "timber.mitre").expect("a type of timber").names = Some(bim_library::Names::same("Glued mitre"));
        let steel = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::steel("HEA 300").expect("a profile of the library"), roll: 0.0 });
        let column = app.add_element("Column", None, steel(DVec3::ZERO, DVec3::new(0.0, 0.0, 6.0))).unwrap();
        let beams = [2.0, 5.0].map(|z| app.add_element("Beam", None, steel(DVec3::new(0.0, 0.0, z), DVec3::new(0.0, 4.0, z))).unwrap());
        let _ = app.update(Message::Escape);
        // every type of the catalogue has a picture
        for t in &app.library.connection_types {
            assert!(suite_library::connections::picture(t).is_some(), "{}", t.id);
        }
        // two elements selected: joined, and then of the type given to the one before
        let of = |app: &App, beam| app.modeller.model.connections_of(beam).find_map(|e| if let Shape::Connection(c) = &e.shape { type_of(&app.library, &c.kind).map(|t| t.id.clone()) } else { None });
        app.select_modelled_all(&[column, beams[0]]);
        let _ = app.update(Message::ModelKey(ModelKey::JoinLast, Language::English));
        assert_eq!(app.modeller.refusal, None);
        app.connection_view.recent.clear();
        let _ = app.update(Message::JoinType("steel.end-plate.m20-2x2".into()));
        assert_eq!(of(&app, beams[0]).as_deref(), Some("steel.end-plate.m20-2x2"));
        app.keep_model_history();
        app.select_modelled_all(&[column, beams[1]]);
        let _ = app.update(Message::ModelKey(ModelKey::JoinLast, Language::English));
        assert_eq!((of(&app, beams[1]).as_deref(), app.modeller.refusal), (Some("steel.end-plate.m20-2x2"), None));
        // the picker of a join of steel lists steel; typed words look among all
        let Shape::Connection(c) = app.defined().expect("the join is selected").shape.clone() else { panic!("a join") };
        let shows = |app: &App, name: &str| crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.join_type_picker(app.theme.palette(), Language::English, &c)).find(name).is_ok();
        assert!(shows(&app, "↺ End plate 15 mm, 2 × 2 M20"));
        // (a mitre is one of both, so the one of timber is called otherwise here)
        let timber = "Glued mitre".to_string();
        assert!(!shows(&app, &timber));
        app.connection_view.find = timber.clone();
        assert!(shows(&app, &timber));
        app.connection_view.find.clear();
        // and it is one step
        let _ = app.update(Message::Undo);
        assert_ne!(of(&app, beams[1]).as_deref(), Some("steel.end-plate.m20-2x2"));
    }

    #[test]
    fn a_join_of_two_walls_takes_its_finish_from_a_type_of_the_library() {
        use bim_core::element::PlanarForm;
        use bim_core::{EdgeFinish, LineJoin, PlanarDef};
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let wall = |start: DVec2, end: DVec2| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None });
        let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
        let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
        let line = LineJoin { gap: Some(0.01), ..LineJoin::default() };
        let join = app.add_element("Joint", None, Shape::Connection(ConnectionDef { line, ..ConnectionDef::new(ConnectionKind::Mitre, a, b) })).unwrap();
        let now = |app: &App| match &app.modeller.model.get(join).expect("the join").shape {
            Shape::Connection(c) => c.clone(),
            _ => panic!("no join"),
        };
        app.select_modelled(join);
        app.keep_model_history();
        assert_eq!(line_type_of(&app.library, &now(&app)).map(|t| t.id.as_str()), Some("planar.mitre"));
        // the type gives the kind and the finish; the gap stays the join's own
        let _ = app.update(Message::JoinType("planar.square".into()));
        assert_eq!((now(&app).kind, now(&app).finish(), now(&app).line.gap), (ConnectionKind::Butt, EdgeFinish::Square, Some(0.01)));
        assert_eq!(line_type_of(&app.library, &now(&app)).map(|t| t.id.as_str()), Some("planar.square"));
        let _ = app.update(Message::Undo);
        assert_eq!((now(&app).kind, now(&app).line), (ConnectionKind::Mitre, line));
        app.select_modelled(join);
        // a type for members is not given to walls
        let _ = app.update(Message::JoinType("steel.butt".into()));
        assert_eq!(now(&app).kind, ConnectionKind::Mitre);
        // one that says how far the walls are kept apart gives the join that, and is its type then
        use bim_library::connection::{Between, ConnectionType, EdgeFinish as Finish, Family, Recipe};
        app.library.add_connection_type(ConnectionType::new("project.prefab", Family::Planar, Between::Planars, Recipe::LineJoin { finish: Finish::Square, bevel: None, gap: Some(0.02) })).unwrap();
        let _ = app.update(Message::JoinType("project.prefab".into()));
        assert_eq!((now(&app).finish(), now(&app).line.gap), (EdgeFinish::Square, Some(0.02)));
        assert_eq!(line_type_of(&app.library, &now(&app)).map(|t| t.id.as_str()), Some("project.prefab"));
        // its properties have the picker, and what was used last is a button in it
        let _ = app.update(Message::JoinType("planar.lap".into()));
        assert_eq!(now(&app).finish(), EdgeFinish::Lap);
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 400.0), app.join_type_picker(app.theme.palette(), Language::English, &now(&app)));
        assert!(pane.find("↺ Line join, half-lapped").is_ok() && pane.find("↺ Butt joint").is_err());
    }

    #[test]
    fn a_joins_picker_lists_favourites_and_the_last_used_and_finds_by_words() {
        let mut app = App::default();
        let p = app.theme.palette();
        let l = Language::English;
        let _ = app.libraries_update(suite_library::LibrariesMessage::Source(suite_library::Source::Project));
        // a favourite of the project, set in its pane and kept with the type
        app.connection_update(ConnectionMessage::Pick("steel.end-plate.m20-2x2".into()));
        app.connection_update(ConnectionMessage::Favourite);
        assert!(app.library.connection_type("steel.end-plate.m20-2x2").unwrap().favourite);
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.connection_pane(p, l, &app.library, Shelf::Project));
            assert!(pane.find("★ Favourite").is_ok());
        }
        // a type given to a join is one of the last used; the latest first, five at most
        app.set_join_type("steel.fin-plate.m20-3");
        app.set_join_type("steel.butt");
        app.set_join_type("steel.fin-plate.m20-3");
        app.set_join_type("no-such-type");
        assert_eq!(app.connection_view.recent, ["steel.fin-plate.m20-3", "steel.butt"]);
        let names = app.library.clone();
        let name = |id: &str| names.connection_type(id).unwrap().name(Lang::En);
        let butt = ConnectionDef::new(ConnectionKind::Butt, bim_core::ElementId(1), bim_core::ElementId(2));
        {
            let mut picker = crate::app::test_ui_of(iced::Size::new(340.0, 400.0), app.join_type_picker(p, l, &butt));
            assert!(picker.find("Type of the library").is_ok());
            // a button each: the favourite, then the last used
            assert!(picker.find(format!("★ {}", name("steel.end-plate.m20-2x2"))).is_ok() && picker.find(format!("↺ {}", name("steel.fin-plate.m20-3"))).is_ok() && picker.find(format!("↺ {}", name("steel.butt"))).is_ok());
        }
        // typed words leave only what they find
        app.connection_update(ConnectionMessage::Find("fin".into()));
        {
            let mut picker = crate::app::test_ui_of(iced::Size::new(340.0, 400.0), app.join_type_picker(p, l, &butt));
            assert!(picker.find(format!("↺ {}", name("steel.fin-plate.m20-3"))).is_ok() && picker.find(format!("★ {}", name("steel.end-plate.m20-2x2"))).is_err());
        }
        // looking at a type, copying one and taking one leave the last used and the words typed
        let key = "steel.end-plate.m20-2x2";
        app.connection_update(ConnectionMessage::Copy);
        app.connection_update(ConnectionMessage::Remove);
        app.connection_update(ConnectionMessage::Pick(key.into()));
        assert_eq!((app.connection_view.recent.len(), app.connection_view.find.as_str()), (2, "fin"));
        // the tiles of the family stand in the same order, with the same marks
        {
            let mut tiles = crate::app::test_ui_of(iced::Size::new(900.0, 4000.0), iced::widget::Column::with_children(app.connection_tiles(p, l, &app.library, Family::Steel)).into());
            assert!(tiles.find(format!("★ {}", name(key))).is_ok() && tiles.find(format!("↺ {}", name("steel.butt"))).is_ok());
        }
        // what the machine keeps of them: a key a line, each once, five at most
        assert_eq!(crate::app::kinds::library::connections::recent_in("a\n\n b \na\nc\nd\ne\nf\n"), ["a", "b", "c", "d", "e"]);
        // no longer a favourite; a type removed leaves the last used as they were
        app.connection_update(ConnectionMessage::Favourite);
        assert!(!app.library.connection_type("steel.end-plate.m20-2x2").unwrap().favourite);
        app.connection_update(ConnectionMessage::Remove);
        assert_eq!(app.connection_view.recent.len(), 2);
    }
}

pub mod drawing_sets {
    #![allow(dead_code)]
    use suite_library::drawing_sets::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use bim_library::annotate::{Described, Frame, Gives, LabelField, Measure, Place};
    use openaec_ui::Language;


    use bim_library::Lang;

    #[test]
    fn the_page_shows_the_drawing_sets_and_the_pane_the_picked_one() {
        let mut app = App::default();
        let p = app.theme.palette();
        assert_eq!(app.drawing_set_tiles(p, Language::English, &app.library).len(), 5);
        app.drawing_set_update(DrawingSetMessage::Pick("structural-plan-100".into()));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.drawing_set_pane(p, Language::English, &app.library));
        assert!(pane.find("structural plan 1:100").is_ok() && pane.find("Label types").is_ok() && pane.find("Rules, in order").is_ok() && pane.find("Preview: what elements get").is_ok());
        assert!(pane.find("IfcBeam L1: \"L1 HEA 200\"").is_ok());
    }

    #[test]
    fn a_set_of_the_project_is_changed_and_one_of_a_library_is_copied() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let p = app.theme.palette();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "architectural-plan-100".to_string();
        app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
        let set = |app: &App, key: &str| app.library.drawing_set(key).cloned().expect("the set");
        // its name and its scale; what is no scale changes nothing
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Name, " Plan of the office ".into()));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Scale, "1:200".into()));
        assert_eq!((set(&app, &key).name(Lang::En), set(&app, &key).scale), ("Plan of the office", Some(200)));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Scale, "x".into()));
        assert_eq!(set(&app, &key).scale, Some(200));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Scale, "".into()));
        assert_eq!((set(&app, &key).scale, scale_of("50"), scale_of("1: 20"), scale_of("0")), (None, Some(Some(50)), Some(Some(20)), None));
        // which elements a rule takes, typed between commas: what is typed stays in the field
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Classes("wall-codes".into()), "IfcWall, IfcSlab, ".into()));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Codes("wall-codes".into()), "22".into()));
        let rule = set(&app, &key).rules.into_iter().find(|r| r.key == "wall-codes").unwrap();
        assert_eq!((rule.filter.classes, rule.filter.codes), (vec!["IfcWall".to_string(), "IfcSlab".to_string()], vec!["22".to_string()]));
        // what it gives: a dimension, or a label the set has
        let length = GivesChoice { gives: Gives::Dimension { measure: Measure::Length, chain: true }, label: String::new() };
        app.drawing_set_update(DrawingSetMessage::Gives("wall-codes".into(), length.clone()));
        app.drawing_set_update(DrawingSetMessage::Gives("rooms".into(), GivesChoice { gives: Gives::Label { label: "no-such-label".into() }, label: String::new() }));
        let rules = set(&app, &key).rules;
        assert_eq!((rules.iter().find(|r| r.key == "wall-codes").map(|r| r.gives.clone()), rules[0].gives.clone()), (Some(length.gives), Gives::Label { label: "room".into() }));
        // the order, one more and one less
        app.drawing_set_update(DrawingSetMessage::Move("openings".into(), true));
        app.drawing_set_update(DrawingSetMessage::RuleAdd);
        app.drawing_set_update(DrawingSetMessage::RuleRemove("wall-lengths".into()));
        assert_eq!(set(&app, &key).rules.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(), ["openings", "rooms", "wall-codes", "external-walls", "rule-1"]);
        assert!(set(&app, &key).check().is_ok());
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.drawing_set_pane(p, l, &app.library));
            assert!(pane.find("+ Rule").is_ok() && pane.find("Remove the drawing set").is_ok() && pane.find("Scale (empty: every scale)").is_ok() && pane.find("Copy to the project").is_err());
            assert!(pane.find("Give back to a library…").is_ok());
            assert!(pane.find("5. new rule (off)").is_ok());
        }
        // a set of another library is not changed there, and is taken as a copy
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        let general = suite_library::general();
        app.drawing_set_update(DrawingSetMessage::Pick("structural-plan-100".into()));
        app.drawing_set_update(DrawingSetMessage::RuleAdd);
        assert_eq!(app.library.drawing_set("structural-plan-100"), general.drawing_set("structural-plan-100"));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.drawing_set_pane(p, l, general));
            assert!(pane.find("Copy to the project").is_ok() && pane.find("+ Rule").is_err() && pane.find("Give back to a library…").is_err());
        }
        app.drawing_set_update(DrawingSetMessage::Copy("structural-plan-100".into()));
        assert_eq!((app.libraries.source, app.drawing_set_view.picked.as_deref()), (Source::Project, Some("structural-plan-100-2")));
        assert_eq!(app.library.drawing_sets.len(), 6);
        // taken away again
        app.drawing_set_update(DrawingSetMessage::Remove);
        assert_eq!((app.library.drawing_sets.len(), app.drawing_set_view.picked.clone()), (5, None));
    }

    #[test]
    fn a_label_type_of_the_project_is_changed() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let p = app.theme.palette();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "structural-plan-100".to_string();
        app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
        let label = |app: &App| app.library.drawing_set(&key).unwrap().label("member").cloned().expect("the member label");
        assert_eq!(label(&app).fields, [LabelField::Name, LabelField::Profile, LabelField::Grade]);
        // what it reads, typed as words; a word that names no field changes nothing and stays typed
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Fields("member".into()), "profile, \"-\", grade, prop:Finish".into()));
        assert_eq!(label(&app).fields, [LabelField::Profile, LabelField::Text("-".into()), LabelField::Grade, LabelField::Property("Finish".into())]);
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Fields("member".into()), "profile, colour".into()));
        assert_eq!((label(&app).fields.len(), app.drawing_set_view.typing.clone()), (4, Some((Field::Fields("member".into()), "profile, colour".to_string()))));
        // its frame, place, leader and text style; a style the standard lacks is not named
        app.drawing_set_update(DrawingSetMessage::LabelFrame("member".into(), Frame::Rounded));
        app.drawing_set_update(DrawingSetMessage::LabelPlace("member".into(), Place::Below));
        app.drawing_set_update(DrawingSetMessage::LabelLeader("member".into(), true));
        app.drawing_set_update(DrawingSetMessage::LabelStyle("member".into(), "3.5".into()));
        app.drawing_set_update(DrawingSetMessage::LabelStyle("member".into(), "99".into()));
        let member = label(&app);
        assert_eq!((member.frame, member.place, member.leader, member.text_style.as_str()), (Frame::Rounded, Place::Below, true, "3.5"));
        assert!(app.library.drawing_set(&key).unwrap().check().is_ok());
        // what a beam gets follows at once
        let beam = Described { class: "IfcBeam".into(), name: "L1".into(), props: vec![("Profile".into(), "HEA 200".into()), ("Grade".into(), "S355".into())], ..Described::default() };
        assert_eq!(app.library.drawing_set(&key).unwrap().annotate(&beam).label.map(|l| l.1).as_deref(), Some("HEA 200 -S355"));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.drawing_set_pane(p, l, &app.library));
        assert!(pane.find("leader").is_ok());
    }

    #[test]
    fn a_rule_asks_a_type_and_a_property_and_a_label_type_is_added_and_taken_away() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "structural-plan-100".to_string();
        app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
        let set = |app: &App| app.library.drawing_set(&key).unwrap().clone();
        let beam = |type_name: &str, steel: &str| Described { class: "IfcBeam".into(), name: "L1".into(), type_name: type_name.into(), props: vec![("Finish".into(), steel.into())], ..Described::default() };
        app.drawing_set_update(DrawingSetMessage::Typed(Field::TypePart("beams".into()), "hea".into()));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Property("beams".into()), "Finish = zinc".into()));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::RuleName("beams".into()), "coated beams".into()));
        let gets = |app: &App, beam: &Described| set(app).annotate(beam).label.is_some();
        assert!(gets(&app, &beam("HEA 200", "Zinc")));
        assert!(!gets(&app, &beam("IPE 200", "Zinc")) && !gets(&app, &beam("HEA 200", "none")));
        assert_eq!(set(&app).rules.iter().find(|r| r.key == "beams").unwrap().names.get(bim_library::Lang::En), "coated beams");
        // a label type more; one a rule gives stays, one no rule gives goes
        app.drawing_set_update(DrawingSetMessage::LabelAdd);
        app.drawing_set_update(DrawingSetMessage::Typed(Field::LabelName("label-1".into()), "coating".into()));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Fields("label-1".into()), "name, prop:Finish".into()));
        app.drawing_set_update(DrawingSetMessage::Typed(Field::Separator("label-1".into()), " / ".into()));
        app.drawing_set_update(DrawingSetMessage::Gives("beams".into(), GivesChoice { gives: Gives::Label { label: "label-1".into() }, label: String::new() }));
        assert_eq!(set(&app).annotate(&beam("HEA 200", "Zinc")).label.map(|l| l.1).as_deref(), Some("L1 / Zinc"));
        app.drawing_set_update(DrawingSetMessage::LabelRemove("label-1".into()));
        assert!(set(&app).label("label-1").is_some() && set(&app).check().is_ok());
        app.drawing_set_update(DrawingSetMessage::Gives("beams".into(), GivesChoice { gives: Gives::Label { label: "member".into() }, label: String::new() }));
        app.drawing_set_update(DrawingSetMessage::LabelRemove("label-1".into()));
        assert!(set(&app).label("label-1").is_none() && set(&app).check().is_ok());
    }

    #[test]
    fn a_rule_added_in_the_editor_is_off_until_it_is_turned_on() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "structural-plan-100".to_string();
        app.drawing_set_update(DrawingSetMessage::Pick(key.clone()));
        let wall = Described { class: "IfcWall".into(), name: "W1".into(), ..Described::default() };
        let label = |app: &App| app.library.drawing_set(&key).unwrap().annotate(&wall).label;
        app.drawing_set_update(DrawingSetMessage::RuleAdd);
        assert_eq!(label(&app), None, "an added rule gives no wall a label yet");
        app.drawing_set_update(DrawingSetMessage::RuleOn("rule-1".into(), true));
        assert!(label(&app).is_some());
        app.drawing_set_update(DrawingSetMessage::RuleOn("rule-1".into(), false));
        assert_eq!(label(&app), None);
        // a rule of the set is turned off the same way
        let beam = Described { class: "IfcBeam".into(), name: "L1".into(), ..Described::default() };
        app.drawing_set_update(DrawingSetMessage::RuleOn("beams".into(), false));
        assert_eq!(app.library.drawing_set(&key).unwrap().annotate(&beam).label, None);
    }
}

pub mod explorer_tab {
    #![allow(dead_code)]
    use suite_library::explorer_tab::*;
    use crate::app::{App, Message};
    use iced::{Color};


    fn simulator(app: &App) -> iced_test::Simulator<'_, Message> {
        crate::app::test_ui(app, iced::Size::new(1400.0, 900.0))
    }

    fn click(app: &mut App, label: &str) {
        let mut ui = simulator(app);
        ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        for m in messages {
            let _ = app.update(m);
        }
    }

    #[test]
    fn the_library_tab_lists_the_starter_library_and_draws_a_picked_type() {
        let mut app = App::default();
        click(&mut app, "Library");
        assert_eq!(app.explorer_tab, crate::app::ExplorerTab::Library);
        click(&mut app, "Walls");
        click(&mut app, "Brickwork-air cavity-PIR insulation-sand-lime brick 360");
        assert_eq!(app.library_view.picked, Some(Pick::BuildUp("wall.cavity-pir-360".into())));
        // its layers are listed under it
        {
            let mut ui = simulator(&app);
            assert!(ui.find("PIR insulation").is_ok());
            assert!(ui.find("Exterior side up").is_ok());
        }
        // the walls closed again, so the steel table is in view
        click(&mut app, "Walls");
        click(&mut app, "Steel profiles");
        click(&mut app, "HEA");
        click(&mut app, "HEA 200");
        assert_eq!(app.library_view.picked, Some(Pick::Steel("HEA 200".into())));
        let mut ui = simulator(&app);
        assert!(ui.find("A 53.8 cm² · Iy 3692 cm⁴ · Iz 1336 cm⁴").is_ok());
    }

    #[test]
    fn the_library_tab_lists_the_system_types_and_draws_one() {
        let mut app = App::default();
        click(&mut app, "Library");
        click(&mut app, "Systems");
        click(&mut app, "Masonry");
        click(&mut app, "Brickwork 100 220×62.5 stretcher bond");
        assert_eq!(app.library_view.picked, Some(Pick::System("system.masonry-waal-stretcher".into())));
        let mut ui = simulator(&app);
        assert!(ui.find("Joints: mortar 10×90").is_ok());
        assert!(ui.find("Panels: brickwork 100").is_ok());
        // its face as the kernel makes it: six bays, eight courses, each shifted course with half
        // a brick at either end
        let face = elevation(app.library.system_type("system.masonry-waal-stretcher").unwrap(), &app.library, Color::BLACK);
        let bricks = face.rects.iter().filter(|(_, c)| *c == [205, 140, 115]).count();
        assert_eq!(bricks, 4 * 6 + 4 * 7);
        // a timber frame's section from the exterior in: the breather membrane, the frame, plywood,
        // the vapour control layer, the service zone, gypsum board
        let frame = app.library.system_type("system.timber-frame-140").unwrap().clone();
        let section = system_section(&frame, &app.library, Color::BLACK);
        let thick: Vec<String> = section.bands.iter().map(|b| format!("{:.4}", b.0)).collect();
        assert_eq!(thick, ["0.0005", "0.1400", "0.0180", "0.0002", "0.0450", "0.0125"]);
        drop(ui);
        click(&mut app, "Timber frames");
        click(&mut app, "Timber frame 38×140 c/c 600");
        let mut ui = simulator(&app);
        assert!(ui.find("Bottom plates 1 · top plates 1 · header 200 mm").is_ok() && ui.find("Prefab units up to 3300 mm").is_ok());
        // its face: the plates through, studs between them
        let face = elevation(&frame, &app.library, Color::BLACK);
        let timber = face.rects.iter().filter(|(_, c)| *c == [205, 165, 115]).map(|(r, _)| r[2] - r[0]).fold(0.0, f64::max);
        assert!((timber - face.size[0]).abs() < 1e-9, "a plate as long as the face");
        // a window in the middle, framed: its header 200 high over the window and its trimmers,
        // nothing in the window itself
        let header = face.rects.iter().find(|(r, _)| (r[3] - r[1] - 0.2).abs() < 1e-9).map(|(r, _)| *r).expect("a header");
        assert!((header[1] - 2.1).abs() < 1e-9 && (header[2] - header[0] - (1.2 + 2.0 * 0.038)).abs() < 1e-9, "{header:?}");
        let middle = (face.size[0] / 2.0, 1.5);
        assert!(face.rects.iter().all(|(r, _)| !(r[0] < middle.0 && middle.0 < r[2] && r[1] < middle.1 && middle.1 < r[3])));
    }
}

pub mod house {
    #![allow(dead_code)]
    use suite_library::house::*;
    use crate::app::ext::*;
    use crate::app::{App, Message};
    use bim_library::house::{Terminator};
    use bim_library::{Lang};
    use openaec_ui::Language;

    use suite_library::{LibrariesMessage, Source};


    #[test]
    fn what_is_typed_is_taken_when_the_style_still_holds_together() {
        let mut app = App::default();
        let lang = Lang::En;
        let _ = app.house_update(HouseMessage::Typed(Typed::Name, "3BM Bouwkunde".into(), lang));
        let _ = app.house_update(HouseMessage::Typed(Typed::City, "Dordrecht".into(), lang));
        assert_eq!((app.house.company.name.as_str(), app.house.company.city.as_str()), ("3BM Bouwkunde", "Dordrecht"));
        // a name cannot be empty: what is typed stays in its field, the style as it was
        let _ = app.house_update(HouseMessage::Typed(Typed::Name, "".into(), lang));
        assert_eq!((app.house.company.name.as_str(), app.house_view.draft.clone(), app.house_view.refused.is_some()), ("3BM Bouwkunde", Some((Typed::Name, String::new())), true));
        let _ = app.house_update(HouseMessage::Typed(Typed::Name, "3BM".into(), lang));
        assert_eq!((app.house.company.name.as_str(), app.house_view.draft.clone(), app.house_view.refused.clone()), ("3BM", None, None));
        // sizes are numbers; a title block wider than the smallest sheet is refused
        let _ = app.house_update(HouseMessage::Typed(Typed::TextHeight, "3,5".into(), lang));
        assert_eq!(app.house.dimensions.text_height, 3.5);
        let _ = app.house_update(HouseMessage::Typed(Typed::TextHeight, "hoog".into(), lang));
        let _ = app.house_update(HouseMessage::Typed(Typed::BlockWidth, "400".into(), lang));
        assert_eq!((app.house.dimensions.text_height, app.house.title_block.width, app.house_view.refused.is_some()), (3.5, 180.0, true));
        let _ = app.house_update(HouseMessage::Terminator(Terminator::Arrow));
        assert_eq!(app.house.dimensions.terminator, Terminator::Arrow);
    }

    #[test]
    fn the_drawings_write_their_dimensions_as_the_house_style_says() {
        use crate::document::Tick;
        let mut app = App::default();
        app.new_model("Level 0");
        app.keep_model_history();
        let look = |app: &App| {
            let s = app.document.dimension_style(0);
            (s.tick, s.tick_size, s.size, s.gap, s.extension)
        };
        let start = look(&app);
        // a change in the house style changes that on the drawings, and nothing else
        let _ = app.update(Message::House(HouseMessage::Typed(Typed::TextHeight, "3,5".into(), Lang::En)));
        assert_eq!(look(&app), (start.0, start.1, 0.0035, start.3, start.4));
        let _ = app.update(Message::House(HouseMessage::Terminator(Terminator::Arrow)));
        assert_eq!((look(&app).0, look(&app).1), (Tick::Arrow, app.house.dimensions.terminator_size / 1000.0));
        // one step takes both back
        let _ = app.update(Message::Undo);
        assert_eq!((look(&app).0, app.house.dimensions.terminator), (start.0, Terminator::Tick));
        // the button gives the drawings all of it; then there is nothing left to give
        let shown = |app: &App| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.house_pane(app.theme.palette(), Language::English)).find("Use on the drawings").is_ok();
        assert!(shown(&app));
        let _ = app.update(Message::House(HouseMessage::UseDimensions));
        let d = app.house.dimensions.clone();
        assert_eq!(look(&app), (Tick::Slash, d.terminator_size / 2000.0, 0.0035, d.gap / 1000.0, d.overshoot / 1000.0));
        assert!(!shown(&app));
    }

    #[test]
    fn the_house_style_names_the_hatch_standard_and_the_project_hatches_by_it() {
        let mut app = App::default();
        let chosen = |app: &App| app.library.hatch_standard().map(|s| s.key.clone());
        assert_eq!((app.house.hatch_standard.clone(), chosen(&app)), (None, Some("openaec".to_string())));
        let _ = app.house_update(HouseMessage::HatchStandard(Some("nen47".into())));
        assert_eq!((app.house.hatch_standard.as_deref(), chosen(&app)), (Some("nen47"), Some("nen47".to_string())));
        // one the project does not have is not named
        let _ = app.house_update(HouseMessage::HatchStandard(Some("din".into())));
        assert_eq!(app.house.hatch_standard.as_deref(), Some("nen47"));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.house_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Hatches by").is_ok(), "the label");
            assert!(pane.find("Hatches").is_ok(), "the caption");
        }
        // none: the library chooses, and what it had chosen stays
        let _ = app.house_update(HouseMessage::HatchStandard(None));
        assert_eq!((app.house.hatch_standard.clone(), chosen(&app)), (None, Some("nen47".to_string())));
        // a house style taken from a project's file brings its standard along
        let mut other = App::default();
        let mut style = other.house.clone();
        style.hatch_standard = Some("nen47".into());
        other.adopt_house(&serde_json::to_value(&style).unwrap());
        assert_eq!(chosen(&other), Some("nen47".to_string()));
    }

    #[test]
    fn a_new_project_starts_with_the_kept_house_style_not_that_of_the_project_before() {
        let mut app = App::default();
        app.new_model("Level 0");
        let _ = app.update(Message::House(HouseMessage::Style("3bm".into())));
        let _ = app.update(Message::House(HouseMessage::Keep));
        // a project with another style was open
        let _ = app.update(Message::House(HouseMessage::Style("openaec".into())));
        let _ = app.update(Message::NewModel("Ground"));
        assert_eq!(app.house.key, "3bm");
        assert!(app.house.has_stamp());
    }

    #[test]
    fn a_whole_house_style_is_chosen_and_the_drawing_frame_apart() {
        let mut app = App::default();
        app.new_model("Level 0");
        app.keep_model_history();
        let _ = app.update(Message::House(HouseMessage::Style("3bm".into())));
        assert_eq!((app.house.company.name.as_str(), app.house.colour("primary"), app.house.has_stamp()), ("3BM", Some([53, 14, 53]), true));
        // the frame of the other office alone, and back to its own
        let _ = app.update(Message::House(HouseMessage::Frame("openaec".into())));
        assert_eq!((app.house.company.name.as_str(), app.house.has_stamp(), app.house.framed().company.name.as_str()), ("3BM", false, "OpenAEC"));
        let _ = app.update(Message::House(HouseMessage::Frame("3bm".into())));
        assert!(app.house.frame.is_none() && app.house.has_stamp());
        // what the project changes differs, until it takes the style again or keeps it
        let shown = |app: &App, word: &str| crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.house_pane(app.theme.palette(), Language::English)).find(word).is_ok();
        assert!(!shown(&app, "Back to the house style") && shown(&app, "Use for every new project"));
        let _ = app.update(Message::House(HouseMessage::Typed(Typed::City, "Town".into(), Lang::Nl)));
        assert!(shown(&app, "Back to the house style"));
        let _ = app.update(Message::House(HouseMessage::Keep));
        assert!(!shown(&app, "Back to the house style") && !shown(&app, "Use for every new project"));
        // a new project starts with the style kept last; with none kept, with the suite's own
        assert_eq!(crate::app::kinds::library::house::first_style(app.house_styles.clone()), app.house);
        assert_eq!(crate::app::kinds::library::house::first_style(Vec::new()).key, "openaec");
        let _ = app.update(Message::House(HouseMessage::Style("openaec".into())));
        let _ = app.update(Message::House(HouseMessage::Style("3bm".into())));
        assert_eq!(app.house.company.city, "Town", "as it was kept");
        // each choice is a step to take back
        let _ = app.update(Message::Undo);
        assert_eq!(app.house.key, "openaec");
    }

    #[test]
    fn the_house_style_takes_a_brand_file_of_the_blueprint() {
        let mut app = App::default();
        let brand = "brand:\n  name: \"OpenAEC Foundation\"\ncolors:\n  primary: \"#D97706\"\n  text_dark: \"#36363E\"\nfonts:\n  heading: \"SpaceGrotesk-Bold\"\n  body: \"Inter-Regular\"\n";
        let _ = app.house_update(HouseMessage::BrandRead(Some(Ok(brand.to_string()))));
        assert_eq!((app.house.company.name.as_str(), app.house.colour("primary"), app.house.colour("text"), app.house.fonts.heading.as_str()), ("OpenAEC Foundation", Some([0xD9, 0x77, 0x06]), Some([0x36, 0x36, 0x3E]), "SpaceGrotesk"));
        assert_eq!((app.house_view.brand.as_deref(), app.house_view.refused.clone()), (Some("5"), None));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.house_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Take from a file").is_ok() && pane.find("Save as a file").is_ok() && pane.find("brand.yaml: 5").is_ok());
        }
        // a file that could not be read, or says nothing of a house style, changes nothing and says so
        let before = app.house.clone();
        let _ = app.house_update(HouseMessage::BrandRead(Some(Err("no such file".into()))));
        assert_eq!((app.house_view.refused.as_deref(), &app.house), (Some("no such file"), &before));
        let _ = app.house_update(HouseMessage::BrandRead(Some(Ok("margins:\n  top_mm: 20\n".into()))));
        assert!(app.house_view.refused.is_some() && app.house == before);
        // nothing picked: nothing happens
        let _ = app.house_update(HouseMessage::BrandRead(None));
        let _ = app.house_update(HouseMessage::BrandSaved(None));
        assert_eq!(app.house, before);
        // saved: the pane says where
        let _ = app.house_update(HouseMessage::BrandSaved(Some(Ok("brand.yaml".to_string()))));
        assert_eq!((app.house_view.brand.as_deref(), app.house_view.refused.clone()), (Some("brand.yaml"), None));
    }

    #[test]
    fn a_colour_is_set_added_and_removed() {
        let mut app = App::default();
        let _ = app.house_update(HouseMessage::Colour("primary".into()));
        let _ = app.house_update(HouseMessage::Typed(Typed::Hex, "#a0522d".into(), Lang::Nl));
        let _ = app.house_update(HouseMessage::Typed(Typed::ColourName, "huiskleur".into(), Lang::Nl));
        let primary = app.house.colours.iter().find(|c| c.key == "primary").unwrap();
        assert_eq!((primary.rgb, primary.names.nl.as_str(), primary.names.en.as_str()), ([160, 82, 45], "huiskleur", "primary"));
        // what is no colour is not taken
        let _ = app.house_update(HouseMessage::Typed(Typed::Hex, "#a05".into(), Lang::Nl));
        assert_eq!(app.house.colour("primary"), Some([160, 82, 45]));
        // a role is not removed; a colour of the office's own is
        let colours = app.house.colours.len();
        let _ = app.house_update(HouseMessage::RemoveColour);
        assert_eq!(app.house.colours.len(), colours);
        let _ = app.house_update(HouseMessage::AddColour);
        assert_eq!((app.house.colours.len(), app.house_view.colour.as_deref()), (colours + 1, Some("own-1")));
        let _ = app.house_update(HouseMessage::RemoveColour);
        assert_eq!((app.house.colours.len(), app.house_view.colour.clone()), (colours, None));
    }

    #[test]
    fn a_house_style_goes_to_another_project_as_a_file_of_its_own() {
        let mut app = App::default();
        let _ = app.house_update(HouseMessage::Typed(Typed::Name, "Office".into(), Lang::En));
        let _ = app.house_update(HouseMessage::Colour("primary".into()));
        let _ = app.house_update(HouseMessage::Typed(Typed::Hex, "#a0522d".into(), Lang::En));
        let bytes = house_bytes(&app.house, "Office.ifcx");
        let mut other = App::default();
        let _ = other.house_update(HouseMessage::FileRead(Some(("Office.ifcx".into(), bytes))));
        assert_eq!((&other.house, other.house_view.file.as_deref(), other.house_view.refused.clone()), (&app.house, Some("Office.ifcx"), None));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 3000.0), other.house_pane(other.theme.palette(), Language::English));
        assert!(pane.find("Save the house style…").is_ok() && pane.find("Open a house style…").is_ok() && pane.find("Office.ifcx").is_ok());
        drop(pane);
        // a file without one changes nothing and says so; no file picked says nothing
        for bytes in [b"no json".to_vec(), br#"{"data": []}"#.to_vec()] {
            let _ = other.house_update(HouseMessage::FileRead(Some(("x.ifcx".into(), bytes))));
            assert!(other.house_view.refused.is_some() && other.house_view.file.is_none() && other.house == app.house);
        }
        let _ = other.house_update(HouseMessage::FileSaved(Some(Ok("Copy.ifcx".into()))));
        let _ = other.house_update(HouseMessage::FileRead(None));
        assert_eq!((other.house_view.file.as_deref(), other.house_view.refused.clone()), (Some("Copy.ifcx"), None));
    }

    #[test]
    fn a_house_style_has_sheet_formats_of_its_own_that_a_sheet_can_have() {
        let mut app = App::default();
        let formats = app.house.sheets.len();
        let _ = app.house_update(HouseMessage::Sheet("A3".into()));
        let _ = app.house_update(HouseMessage::AddSheet);
        assert_eq!((app.house.sheets.len(), app.house_view.sheet.as_deref()), (formats + 1, Some("A3-2")));
        for (field, typed) in [(Typed::SheetKey, "Strip"), (Typed::SheetWidth, "900"), (Typed::SheetMargin(0), "15")] {
            let _ = app.house_update(HouseMessage::Typed(field, typed.into(), Lang::En));
        }
        assert_eq!(app.house.sheet("Strip").map(|s| (s.width, s.height, s.margins[0])), Some((900.0, 297.0, 15.0)));
        // a sheet can be on it; the usual papers stay
        let papers = app.sheet_papers();
        assert!(papers.contains(&("Strip".to_string(), [0.9, 0.297])) && papers.iter().any(|p| p.0 == "A1"));
        // one its title block does not fit on is refused, as is a name another format has
        for (field, typed) in [(Typed::SheetWidth, "100"), (Typed::SheetKey, "A1")] {
            let _ = app.house_update(HouseMessage::Typed(field, typed.into(), Lang::En));
            assert!(app.house_view.refused.is_some() && app.house.sheet("Strip").is_some_and(|s| s.width == 900.0), "{typed}");
        }
        let _ = app.house_update(HouseMessage::RemoveSheet);
        assert_eq!(app.house.sheets.len(), formats);
        // the last one stays
        for _ in 0..formats + 1 {
            let _ = app.house_update(HouseMessage::RemoveSheet);
        }
        assert_eq!(app.house.sheets.len(), 1);
    }

    #[test]
    fn the_company_page_shows_the_house_style_and_its_pane_sets_it() {
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Company));
        let _ = app.house_update(HouseMessage::Sheet("A1".into()));
        assert_eq!(app.sample_sheet().map(|s| s.key.as_str()), Some("A1"));
        assert_eq!((app.house_colour_tiles(app.theme.palette(), Language::English).len(), app.house_sheet_tiles(app.theme.palette()).len()), (7, 5));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.house_pane(app.theme.palette(), Language::English));
        assert!(pane.find("OpenAEC").is_ok() && pane.find("Trade register").is_ok() && pane.find("End of the dimension line").is_ok());
        assert!(pane.find("A1 · 841 × 594 mm · sample sheet").is_ok());
    }

    #[test]
    fn the_house_style_is_kept_with_the_project_and_taken_back() {
        let mut app = App::default();
        app.new_model("Level 0");
        let _ = app.update(Message::House(HouseMessage::Typed(Typed::Name, "3BM".into(), Lang::Nl)));
        // the file of the project holds it as a node, and a project that opens it takes it over
        let shown = app.modeller.shown.and_then(|id| app.models.iter().find(|e| e.model.id == id)).expect("the model shows").model.clone();
        let node = shown.project.types.iter().find(|n| n["attributes"].get(bim_library::house::HOUSE_STYLE).is_some()).expect("the house style's node");
        let mut other = App::default();
        other.adopt_house(&node["attributes"][bim_library::house::HOUSE_STYLE]);
        assert_eq!(other.house, app.house);
        // a change of it is a step to take back
        let _ = app.update(Message::Undo);
        assert_eq!(app.house.company.name, "OpenAEC");
        let _ = app.update(Message::Redo);
        assert_eq!(app.house.company.name, "3BM");
    }
}

pub mod materials {
    #![allow(dead_code)]
    use suite_library::materials::*;
    use crate::app::ext::*;
    use suite_library::{Shelf};
    use crate::app::{App};
    use bim_library::{Below, HatchKind, Lang, Library, Material, Names};
    use openaec_ui::Language;

    use suite_library::{LibrariesMessage, Source};


    #[test]
    fn a_material_takes_a_hatch_of_its_own_from_the_catalogue() {
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        assert_eq!(app.library.material("timber").unwrap().sign.as_deref(), Some("openaec-12"), "timber starts with the softwood sign");
        let _ = app.material_update(MaterialMessage::Sign(Some("openaec-12-oak".into())));
        assert_eq!(app.library.material("timber").unwrap().catalogue_hatch().map(|h| h.name(Lang::En)), Some("oak"));
        // what the catalogue lacks is not taken; none: drawn by its hatch kind again
        let _ = app.material_update(MaterialMessage::Sign(Some("openaec-99".into())));
        assert_eq!(app.library.material("timber").unwrap().sign, None);
        let _ = app.material_update(MaterialMessage::Sign(Some("openaec-12-oak".into())));
        let _ = app.material_update(MaterialMessage::Sign(None));
        assert_eq!(app.library.material("timber").unwrap().sign, None);
        // the pane offers the hatches of the catalogue
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1100.0), app.material_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Hatch of its own").is_ok());
    }

    #[test]
    fn a_material_is_hatched_by_the_chosen_standard() {
        use bim_library::MaterialHatch;
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let pattern = |app: &App| crate::hatching::cut_pattern(&app.library, app.library.material("timber").unwrap()).expect("timber has a hatch");
        let coloured = pattern(&app);
        assert_eq!(coloured.fill, bim_library::hatch::hatch("openaec-12").unwrap().fill, "the suite's own standard is the chosen one");
        // NEN 47 chosen: the same sign, in black on the paper
        let _ = app.material_update(MaterialMessage::Standard("nen47".into()));
        assert_eq!(app.library.hatch_standard().map(|s| s.key.as_str()), Some("nen47"));
        let black = pattern(&app);
        assert_eq!((black.fill, black.grids.clone()), (None, coloured.grids.clone()));
        assert!(app.library.material("timber").unwrap().hatches.is_empty(), "choosing a standard names nothing");
        // its own hatch under it, drawn from 1 : 100, and nothing on a smaller drawing
        let _ = app.material_update(MaterialMessage::Cut(Some("nen47-13".into())));
        let _ = app.material_update(MaterialMessage::Face(Some("nen47-14".into())));
        let _ = app.material_update(MaterialMessage::From("1 : 100".into()));
        assert_eq!(app.library.material_hatch("timber"), Some(MaterialHatch { cut: Some("nen47-13".into()), face: Some("nen47-14".into()), from: 100.0, below: Below::Fill }));
        let own = pattern(&app);
        assert_eq!((own.from, own.below), (100.0, Some(app.library.material("timber").unwrap().colour)), "a hatch without a colour leaves the material's");
        assert_eq!((own.clone().at(100.0), own.clone().at(200.0).grids.len(), own.clone().at(200.0).fill), (own.clone(), 0, own.below));
        let _ = app.material_update(MaterialMessage::Below(Below::Nothing));
        assert_eq!(pattern(&app).at(200.0).look().0, [255; 3], "the paper");
        // what is no scale or no hatch is not taken; what was typed stays in its field
        let _ = app.material_update(MaterialMessage::From("often".into()));
        let _ = app.material_update(MaterialMessage::Cut(Some("nen47-999".into())));
        assert_eq!((app.library.material_hatch("timber").map(|h| (h.cut, h.from)), app.material_view.from.as_deref()), (Some((Some("nen47-13".into()), 100.0)), Some("often")));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1500.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Hatch by standard").is_ok() && pane.find("Face seen").is_ok() && pane.find("Hatched from scale 1 :").is_ok() && pane.find("On a smaller drawing").is_ok() && pane.find("By the material's sign").is_ok());
            assert!(pane.find("Name of the standard").is_err(), "NEN 47 keeps its name");
        }
        // the other standard still has what the sign gives
        let _ = app.material_update(MaterialMessage::Standard("openaec".into()));
        assert_eq!((pattern(&app), app.material_view.from.clone()), (coloured.clone(), None));
        // a standard of the project: a copy of the chosen one, chosen and named
        let _ = app.material_update(MaterialMessage::Standard("nen47".into()));
        let _ = app.material_update(MaterialMessage::AddStandard);
        assert_eq!(app.library.hatch_standards.iter().map(|s| (s.key.as_str(), s.chosen)).collect::<Vec<_>>(), [("openaec", false), ("nen47", false), ("own-standard", true)]);
        assert_eq!(app.library.material_hatch("timber").and_then(|h| h.cut).as_deref(), Some("nen47-13"), "what the materials name comes along");
        let _ = app.material_update(MaterialMessage::StandardNamed("Bureau ".into()));
        assert_eq!(app.library.hatch_standard().map(|s| s.name(Lang::Nl)), Some("Bureau"));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1500.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Name of the standard").is_ok());
        }
        // by the material's sign again under the project's standard; NEN 47 keeps its own
        let _ = app.material_update(MaterialMessage::Usual);
        assert_eq!(app.library.material_hatch("timber"), Some(MaterialHatch { cut: Some("nen47-12".into()), ..MaterialHatch::default() }));
        let _ = app.material_update(MaterialMessage::Standard("nen47".into()));
        let _ = app.material_update(MaterialMessage::StandardNamed("Other".into()));
        assert_eq!((app.library.material_hatch("timber").and_then(|h| h.cut).as_deref(), app.library.hatch_standard().map(|s| s.name(Lang::En))), (Some("nen47-13"), Some("NEN 47")));
        // the model's parts take the hatch of the chosen standard
        let parts = crate::hatching::part_materials(&app.library);
        let timber = parts.iter().find(|part| part.name == "timber").expect("timber");
        assert_eq!(timber.pattern.as_ref().map(|p| p.from), Some(100.0));
    }

    #[test]
    fn the_physics_of_a_material_are_typed_and_taken_with_a_source_and_a_date() {
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let physics = |app: &App| app.library.physics("timber").map(|(p, o)| (p.conductivity, p.density, p.fire_class, o.source.clone(), o.date.clone()));
        // a value alone is not taken: it needs a source and a date, and the pane says so
        let _ = app.material_update(MaterialMessage::Property(Prop::Conductivity, "0,13".into()));
        assert_eq!((physics(&app), app.material_view.props_refused.is_some()), (None, true));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Physics").is_ok() && pane.find("Conductivity λ (W/mK)").is_ok() && pane.find("Fire class").is_ok() && pane.find("Not taken. (Not an aspect: it needs a source.)").is_ok());
        }
        let _ = app.material_update(MaterialMessage::Property(Prop::Source, "the maker".into()));
        assert!(app.material_view.props_refused.is_some());
        let _ = app.material_update(MaterialMessage::Property(Prop::Date, "2026-11-23".into()));
        assert_eq!((physics(&app), app.material_view.props_refused.clone()), (Some((Some(0.13), None, None, "the maker".to_string(), "2026-11-23".to_string())), None));
        // more values; what is no value stays in its field and what was taken stays
        let _ = app.material_update(MaterialMessage::Property(Prop::Density, "460".into()));
        let _ = app.material_update(MaterialMessage::Property(Prop::Fire, "D-s2,d0".into()));
        let _ = app.material_update(MaterialMessage::Property(Prop::Fire, "Z".into()));
        let _ = app.material_update(MaterialMessage::Property(Prop::Density, "heavy".into()));
        assert_eq!(physics(&app).map(|p| (p.1, p.2)), Some((Some(460.0), Some("D-s2,d0".to_string()))));
        assert_eq!((app.material_view.props.as_ref().map(|f| f[Prop::Density.at()].as_str()), app.material_view.props_refused.is_some()), (Some("heavy"), true));
        // another material shows its own fields
        let _ = app.material_update(MaterialMessage::Pick("steel".into()));
        assert_eq!((app.material_view.props.clone(), props_of(&app.library, "steel"), props_of(&app.library, "timber")[1].as_str()), (None, Default::default(), "0.13"));
    }

    #[test]
    fn the_makers_data_of_a_material_are_typed_and_taken_with_a_source_and_a_date() {
        use crate::app::kinds::library::materials::MakerProp;
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let item = bim_library::ifcx::material_path("timber");
        let maker = |app: &App| app.library.maker(&item).map(|(m, o)| (m.article, m.gtin, o.source.clone(), o.date.clone()));
        // data alone are not taken: they need a source and a date, and the pane says so
        let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Article, "AB-12".into()));
        assert_eq!((maker(&app), app.material_view.maker_refused.is_some()), (None, true));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Maker").is_ok() && pane.find("Article number").is_ok() && pane.find("GTIN").is_ok() && pane.find("Link").is_ok());
        }
        let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Source, "a data sheet".into()));
        let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Date, "2026-12-03".into()));
        assert_eq!((maker(&app), app.material_view.maker_refused.clone()), (Some((Some("AB-12".to_string()), None, "a data sheet".to_string(), "2026-12-03".to_string())), None));
        // a GTIN with its check digit is taken, one without stays in its field and the data stay
        let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Gtin, "4006381333931".into()));
        let _ = app.material_update(MaterialMessage::MakerData(MakerProp::Gtin, "4006381333932".into()));
        assert_eq!(maker(&app).map(|m| m.1), Some(Some("4006381333931".to_string())));
        assert_eq!((app.material_view.maker.as_ref().map(|f| f[MakerProp::Gtin.at()].as_str()), app.material_view.maker_refused.is_some()), (Some("4006381333932"), true));
        // another material shows its own fields
        let _ = app.material_update(MaterialMessage::Pick("steel".into()));
        assert_eq!(app.material_view.maker, None);
    }

    #[test]
    fn an_item_is_compared_with_another_of_its_kind_in_its_pane() {
        use suite_library::{compare::CompareExt, materials::MaterialMessage, LibrariesMessage};
        let mut app = App::default();
        assert!(app.compared().is_none(), "nothing is picked");
        let (a, b) = (app.library.materials[0].key.clone(), app.library.materials[1].key.clone());
        let _ = app.material_update(MaterialMessage::Pick(a.clone()));
        assert_eq!(app.compared(), Some((bim_library::compare::Kind::Material, a.clone())));
        let _ = app.libraries_update(LibrariesMessage::Beside(Some(b.clone())));
        assert_eq!(app.libraries.beside.as_deref(), Some(b.as_str()));
        let name = app.library.material(&b).unwrap().name(Lang::En).to_string();
        let rows = app.library.compare(bim_library::compare::Kind::Material, &a, &b, Lang::En);
        assert!(rows.iter().any(|r| !r.same() && r.values[1].as_deref() == Some(name.as_str())));
        // drawn, with and without the other item
        let _ = app.compare_pane(app.theme.palette(), openaec_ui::Language::English);
        let _ = app.libraries_update(LibrariesMessage::Beside(None));
        let _ = app.compare_pane(app.theme.palette(), openaec_ui::Language::Dutch);
        assert!(app.libraries.beside.is_none());
    }

    #[test]
    fn a_type_has_a_price_of_its_own_and_the_prices_go_to_an_estimate() {
        use crate::app::Message;
        use suite_library::{buildups::BuildUpMessage, profiles::ProfileMessage};
        use suite_library::prices::{catalogue_bytes, PriceMessage, PricesExt};
        use bim_library::cost::Unit;
        let mut app = App::default();
        let wall = app.library.buildups[0].id.clone();
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(wall.clone())));
        let item = bim_library::ifcx::buildup_path(&wall);
        assert_eq!(app.priced_type().as_deref(), Some(item.as_str()));
        assert!(catalogue_bytes(&app.library, "2026-12-24").is_none(), "no price is made up");
        for (field, typed) in [(Price::Material, "48"), (Price::Labour, "31,5")] {
            let _ = app.update(Message::Price(PriceMessage::Typed(field, typed.into())));
        }
        assert!(app.library.cost(&item).is_none() && app.price_view.refused.is_some(), "not without a source and a date");
        for (field, typed) in [(Price::Source, "an offer"), (Price::Date, "2026-03-12")] {
            let _ = app.update(Message::Price(PriceMessage::Typed(field, typed.into())));
        }
        assert_eq!(app.library.cost(&item).map(|(c, o)| (c.unit, c.unit_price(), o.source.clone())), Some((Unit::SquareMetre, 79.5, "an offer".to_string())));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.price_pane(app.theme.palette(), Language::English));
            assert!(pane.find("79.50 EUR/m²").is_ok() && pane.find("Remove the price").is_ok() && pane.find("Save all prices for an estimate…").is_ok());
        }
        // the catalogue has an article for each part of the price
        let (bytes, taken, left) = catalogue_bytes(&app.library, "2026-12-24").unwrap();
        let catalogue: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!((catalogue["resources"].as_array().map(Vec::len), catalogue["version"].as_str(), taken, left), (Some(2), Some("2026-12-24"), 1, 0));
        // a linear type is priced per metre, and what was typed for the wall is not its price
        let beam = app.library.linear_types[0].id.clone();
        let _ = app.update(Message::Profile(ProfileMessage::Pick(beam.clone())));
        let line = bim_library::ifcx::linear_type_path(&beam);
        assert_eq!((app.priced_type().as_deref(), app.typed_price(&line).1, app.typed_price(&line).0[Price::Material.at()].as_str()), (Some(line.as_str()), Unit::Metre, ""));
        // taken away in one step, and that step taken back
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(wall)));
        let _ = app.update(Message::Price(PriceMessage::Remove));
        assert!(app.library.cost(&item).is_none());
        let _ = app.update(Message::Undo);
        assert_eq!(app.library.cost(&item).map(|(c, _)| c.unit_price()), Some(79.5));
    }

    #[test]
    fn the_price_of_a_material_is_typed_and_taken_with_a_source_and_a_date() {
        use bim_library::cost::Unit;
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let item = bim_library::ifcx::material_path("timber");
        let cost = |app: &App| app.library.cost(&item).map(|(c, o)| (c.unit, c.unit_price(), c.verified, c.index.map(|i| i.value), o.source.clone(), o.region.clone()));
        // parts alone are not taken: a price needs a source and a date
        let _ = app.material_update(MaterialMessage::Priced(Price::Material, "450".into()));
        let _ = app.material_update(MaterialMessage::Priced(Price::Labour, "12,5".into()));
        assert_eq!((cost(&app), app.material_view.price_refused.is_some()), (None, true));
        let _ = app.material_update(MaterialMessage::Priced(Price::Source, "an offer".into()));
        let _ = app.material_update(MaterialMessage::Priced(Price::Date, "2026-03-12".into()));
        assert_eq!((cost(&app), app.material_view.price_refused.clone()), (Some((Unit::CubicMetre, 462.5, false, None, "an offer".to_string(), None)), None));
        // its unit, its region, its index and whether it is verified
        let _ = app.material_update(MaterialMessage::PriceUnit(Unit::Metre));
        let _ = app.material_update(MaterialMessage::Priced(Price::Region, "NL".into()));
        let _ = app.material_update(MaterialMessage::Priced(Price::IndexName, "BDB".into()));
        assert!(app.material_view.price_refused.is_some(), "an index needs its value");
        let _ = app.material_update(MaterialMessage::Priced(Price::IndexValue, "120".into()));
        let _ = app.material_update(MaterialMessage::PriceVerified(true));
        assert_eq!(cost(&app), Some((Unit::Metre, 462.5, true, Some(120.0), "an offer".to_string(), Some("NL".to_string()))));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2200.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Costs").is_ok() && pane.find("Price per").is_ok() && pane.find("Source of the price").is_ok() && pane.find("462.50 EUR/m").is_ok() && pane.find("Remove the price").is_ok());
        }
        // what is no number stays in its field and what was taken stays
        let _ = app.material_update(MaterialMessage::Priced(Price::Material, "much".into()));
        assert_eq!((cost(&app).map(|c| c.1), app.material_view.price_refused.is_some()), (Some(462.5), true));
        // the fields of a material read back what the library has; taken away, nothing is left
        assert_eq!(price_of(&app.library, "timber").0[Price::Labour.at()], "12.5");
        let _ = app.material_update(MaterialMessage::PriceRemove);
        assert_eq!((cost(&app), app.material_view.price.clone(), price_of(&app.library, "timber").0[Price::Currency.at()].as_str()), (None, None, "EUR"));
    }

    #[test]
    fn the_project_says_the_level_of_detail_its_drawings_show_at() {
        use bim_library::detail::Detail;
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let timber = app.library.material("timber").unwrap().clone();
        let hatched = |app: &App| crate::hatching::cut_pattern(&app.library, &timber).is_some_and(|p| !p.grids.is_empty() || p.fill.is_some() || p.solid);
        assert!(hatched(&app) && app.library.shown_detail() == Detail::D350);
        let _ = app.material_update(MaterialMessage::Detail(Detail::D200));
        assert!(!hatched(&app) && app.library.detail == Some(Detail::D200));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2600.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Level of detail of the project").is_ok());
        }
        let _ = app.material_update(MaterialMessage::Detail(Detail::D500));
        assert!(hatched(&app));
    }

    #[test]
    fn a_material_has_a_grade_and_a_timber_class_says_what_it_bears() {
        let mut app = App::default();
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let _ = app.material_update(MaterialMessage::Graded(" C24 ".into()));
        assert_eq!(app.library.material("timber").unwrap().grade.as_deref(), Some("C24"));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Grade").is_ok() && pane.find("fm,k 24 · ft,0,k 14 · fc,0,k 21 · fv,k 4 N/mm²").is_ok() && pane.find("E0,mean 11000 · Gmean 690 N/mm² · ρk 350 kg/m³").is_ok());
        }
        // of a timber class the pane also has the factor and the standard
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("γM 1.3").is_ok() && pane.find("EN 338, as Project Ocondat has it").is_ok());
        }
        // a class of concrete, of steel: its values, its factor, the standard and the table
        let _ = app.material_update(MaterialMessage::Graded("c20/25".into()));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("fck 20 · fck,cube 25 · fcm 28 · fctm 2.2 · fctk,0.05 1.5 · fctk,0.95 2.9 · Ecm 30000 N/mm²").is_ok() && pane.find("γC 1.5").is_ok() && pane.find("EN 1992-1-1:2004, table 3.1").is_ok());
            assert!(pane.find("No strength class of a standard: it has no values.").is_err());
        }
        // a grade no standard has is kept as it is typed, and the pane says it has no values
        let _ = app.material_update(MaterialMessage::Graded("C25/35".into()));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("No strength class of a standard: it has no values.").is_ok());
        }
        // picked from the list: the class's own name is the grade
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Class of a standard").is_ok());
        }
        assert_eq!((family_name(bim_library::Family::Bolt, Language::English), family_name(bim_library::Family::Reinforcement, Language::Dutch)), ("bolts", "betonstaal"));
        // a grade that is no timber class is kept as it is typed; an empty one is none
        let _ = app.material_update(MaterialMessage::Graded("S355".into()));
        assert_eq!((app.library.material("timber").unwrap().grade.as_deref(), app.library.material("timber").unwrap().timber_grade()), (Some("S355"), None));
        let _ = app.material_update(MaterialMessage::Graded("  ".into()));
        assert_eq!(app.library.material("timber").unwrap().grade, None);
    }

    #[test]
    fn a_concrete_names_its_exposure_classes_and_the_pane_says_when_it_is_too_weak() {
        let mut app = App::default();
        let pane = |app: &App, find: &str| crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::English)).find(find).is_ok();
        // of a material that is no concrete the pane has no exposure classes
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        assert!(!pane(&app, "Exposure classes") && !pane(&app, "XC4"));
        // a concrete has every class to set
        let _ = app.material_update(MaterialMessage::Pick("concrete".into()));
        assert!(pane(&app, "Exposure classes") && pane(&app, "X0") && pane(&app, "XC4") && pane(&app, "XA3"));
        assert!(!pane(&app, "XC4 · carbonation: wet and dry in turn · C30/37"));
        let _ = app.material_update(MaterialMessage::Exposed("XF1".into(), true));
        let _ = app.material_update(MaterialMessage::Exposed("XC4".into(), true));
        assert_eq!(app.library.material("concrete").unwrap().exposure, ["XC4", "XF1"]);
        assert!(pane(&app, "XC4 · carbonation: wet and dry in turn · C30/37") && pane(&app, "XF1 · freezing and thawing: moderately saturated, without de-icing salt · C30/37"));
        // without a strength class nothing is said of its strength; with one that is too low it is
        assert!(!pane(&app, "Too weak for XC4: C30/37 (EN 1992-1-1, table E.1N)"));
        let _ = app.material_update(MaterialMessage::Graded("C20/25".into()));
        assert!(pane(&app, "Too weak for XC4: C30/37 (EN 1992-1-1, table E.1N)"));
        let _ = app.material_update(MaterialMessage::Graded("C30/37".into()));
        assert!(!pane(&app, "Too weak for XC4: C30/37 (EN 1992-1-1, table E.1N)"));
        // in Dutch the classes are said in Dutch
        {
            let mut dutch = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.material_pane(app.theme.palette(), Language::Dutch));
            assert!(dutch.find("Milieuklassen").is_ok() && dutch.find("XC4 · carbonatatie: afwisselend nat en droog · C30/37").is_ok());
        }
        // set off again, and a name that is no class changes nothing
        let _ = app.material_update(MaterialMessage::Exposed("XC4".into(), false));
        let _ = app.material_update(MaterialMessage::Exposed("XQ1".into(), true));
        assert_eq!(app.library.material("concrete").unwrap().exposure, ["XF1"]);
        // a material that is no concrete but named a class in its file still shows it
        let _ = app.material_update(MaterialMessage::Pick("timber".into()));
        let _ = app.material_update(MaterialMessage::Exposed("XC1".into(), true));
        assert!(pane(&app, "XC1 · carbonation: dry or always wet · C20/25"));
        // the families that came with prestressing steel, aluminium and mortar have a name
        assert_eq!(bim_library::Family::ALL.map(|f| family_name(f, Language::Dutch)), ["beton", "constructiestaal", "betonstaal", "voorspanstaal", "bouten", "aluminium", "metselmortel", "hout"]);
    }

    #[test]
    fn the_dutch_library_has_the_materials_of_ocondat() {
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Country(suite_library::Country::Netherlands));
        let dutch = app.shelf(Shelf::Netherlands).clone();
        for key in ["spruce", "bluestone", "steel-s355", "concrete-c20-25", "stone-wool", "reed"] {
            assert!(dutch.material(key).is_some(), "{key}");
        }
        assert!(dutch.materials.len() > 100);
        // one of them is edited as a copy in the project, with its hatch
        let _ = app.material_update(MaterialMessage::Copy(Shelf::Netherlands, "bluestone".into()));
        assert_eq!(app.library.material("bluestone").and_then(|m| m.sign.as_deref()), Some("openaec-9-bluestone"));
    }

    #[test]
    fn a_material_is_named_coloured_and_hatched() {
        let mut app = App::default();
        let materials = app.library.materials.len();
        // a material more: grey, the general hatch, picked to be edited
        let _ = app.material_update(MaterialMessage::Add);
        let key = app.material_view.picked.clone().expect("the new material is picked");
        let material = |app: &App| app.library.material(&key).unwrap().clone();
        assert_eq!((app.library.materials.len(), key.as_str(), material(&app).hatch), (materials + 1, "own-material-1", HatchKind::Generic));
        // its name in a language, as it is typed; a name cannot be empty, its field can
        let _ = app.material_update(MaterialMessage::Named(Lang::Nl, "leem ".into()));
        assert_eq!((material(&app).name(Lang::Nl), material(&app).name(Lang::En)), ("leem", "new material"));
        assert_eq!(app.material_view.name, Some((Lang::Nl, "leem ".to_string())), "what was typed stays in its field");
        let _ = app.material_update(MaterialMessage::Named(Lang::En, "loam".into()));
        let _ = app.material_update(MaterialMessage::Named(Lang::En, String::new()));
        assert_eq!((material(&app).name(Lang::En), app.material_view.name.clone()), ("loam", Some((Lang::En, String::new()))));
        // its colour: typed in full, or a channel at a time
        let _ = app.material_update(MaterialMessage::Hex("#a0522d".into()));
        assert_eq!(material(&app).colour, [160, 82, 45]);
        let _ = app.material_update(MaterialMessage::Hex("#a05".into()));
        assert_eq!((material(&app).colour, app.material_view.hex.as_deref()), ([160, 82, 45], Some("#a05")), "not before it is a colour");
        let _ = app.material_update(MaterialMessage::Channel(2, 0));
        let _ = app.material_update(MaterialMessage::Shown);
        assert_eq!((material(&app).colour, app.material_view.hex.clone()), ([160, 82, 0], None));
        // its hatch, and its key as it was
        let _ = app.material_update(MaterialMessage::Hatch(HatchKind::Brick));
        assert_eq!((material(&app).hatch, material(&app).key), (HatchKind::Brick, key.clone()));
        // a copy to change, told apart by its names, and gone again
        let _ = app.material_update(MaterialMessage::Duplicate);
        let copy = app.material_view.picked.clone().unwrap();
        assert_ne!(copy, key);
        assert_eq!((app.library.material(&copy).unwrap().name(Lang::Nl), app.library.material(&copy).unwrap().colour), ("leem 2", [160, 82, 0]));
        let _ = app.material_update(MaterialMessage::Remove);
        assert!(app.library.material(&copy).is_none() && app.material_view.picked.is_none() && app.library.material(&key).is_some());
    }

    #[test]
    fn a_material_a_type_is_made_of_is_not_removed() {
        let mut app = App::default();
        // concrete: build-ups and columns are made of it
        let [buildups, linear, _] = users(&app.library, "concrete");
        assert!(buildups > 0 && linear > 0);
        let _ = app.material_update(MaterialMessage::Pick("concrete".into()));
        let _ = app.material_update(MaterialMessage::Remove);
        assert!(app.library.material("concrete").is_some());
        assert_eq!(app.material_view.in_use, Some(users(&app.library, "concrete").iter().sum()));
        // every type still checks, and a change takes the remark away
        assert!(app.library.buildups.iter().all(|b| b.check(&app.library.materials).is_ok()));
        let _ = app.material_update(MaterialMessage::Hatch(HatchKind::Concrete));
        assert_eq!(app.material_view.in_use, None);
        // one no type is made of goes
        let _ = app.material_update(MaterialMessage::Add);
        let key = app.material_view.picked.clone().unwrap();
        assert_eq!(users(&app.library, &key), [0, 0, 0]);
        let _ = app.material_update(MaterialMessage::Remove);
        assert!(app.library.material(&key).is_none());
    }

    #[test]
    fn a_material_of_another_library_is_edited_as_a_copy_under_its_key() {
        let mut app = App::default();
        // one the project has not got: it comes under the key it had
        let other = Material::new("rammed-earth", Names::same("stampleem"), HatchKind::Generic, [150, 110, 80]);
        let mut from = Library::default();
        from.add_material(other.clone()).unwrap();
        assert_eq!(copy(&mut app.library, &from, "rammed-earth").as_deref(), Ok("rammed-earth"));
        assert_eq!(app.library.material("rammed-earth"), Some(&other));
        // one the project has: its own is the one edited, and there is no second
        let materials = app.library.materials.len();
        let _ = app.libraries_update(LibrariesMessage::Search("concrete".into()));
        let _ = app.material_update(MaterialMessage::Copy(Shelf::General, "concrete".into()));
        assert_eq!((app.library.materials.len(), app.material_view.picked.as_deref()), (materials, Some("concrete")));
        assert_eq!((app.libraries.source, app.libraries.query.as_str()), (Source::Project, ""));
        // the right pane edits what was picked last: a material, a build-up or a linear type
        let wall = app.library.buildups[0].id.clone();
        let _ = app.buildup_update(suite_library::buildups::BuildUpMessage::Pick(wall.clone()));
        assert_eq!((app.material_view.picked.clone(), app.buildup_view.picked.clone()), (None, Some(wall)));
        let _ = app.material_update(MaterialMessage::Pick("steel".into()));
        assert_eq!((app.material_view.picked.as_deref(), app.buildup_view.picked.clone(), app.profile_view.picked.clone()), (Some("steel"), None, None));
        let column = app.library.linear_types[0].id.clone();
        let _ = app.profile_update(suite_library::profiles::ProfileMessage::Pick(column.clone()));
        assert_eq!((app.material_view.picked.clone(), app.profile_view.picked.clone()), (None, Some(column)));
    }

    #[test]
    fn the_project_page_shows_the_materials_and_the_pane_edits_the_picked_one() {
        let mut app = App::default();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        {
            // the project's first category: its materials, a tile each, and one to make another
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), l));
            assert!(page.find("Materials").is_ok() && page.find("+ Material").is_ok() && page.find("brickwork").is_ok() && page.find("PIR insulation").is_ok());
        }
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 800.0), app.material_pane(app.theme.palette(), l));
            assert!(pane.find("Pick a material on the page to edit it.").is_ok());
        }
        let _ = app.material_update(MaterialMessage::Pick("brick".into()));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.material_pane(app.theme.palette(), l));
        assert!(pane.find("IfcMaterial · brick").is_ok() && pane.find("Nederlands").is_ok() && pane.find("Français").is_ok());
        // the hatches to pick from, named after the general library's materials, and what is
        // made of it
        assert!(pane.find("sand-lime brick").is_ok() && pane.find("air cavity").is_ok() && pane.find("Used by").is_ok() && pane.find("Duplicate").is_ok());
    }
}

pub mod objects {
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
        // the starter has a generic object of each group
        for group in ObjectGroup::ALL {
            assert_eq!(app.object_tiles(p, Language::English, &app.library, group).len(), 1, "{group:?}");
        }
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
        assert_eq!((now.name(Lang::En), now.name(Lang::Nl), now.size, now.base), ("line luminaire 1200", "armatuur", [1.2, 0.0625, 0.08], 2.6));
        assert_eq!((app.object_view.draft.clone(), app.object_view.refused.clone()), (None, None));
        // what does not hold together stays in the field; the object keeps what it had
        app.object_update(ObjectMessage::Typed(Field::Size(2), "8o".into()));
        assert_eq!((object(&app, &id).size[2], app.object_view.draft.clone(), app.object_view.refused.is_some()), (0.08, Some((Field::Size(2), "8o".into())), false), "no number");
        app.object_update(ObjectMessage::Typed(Field::Size(2), "0".into()));
        assert!(object(&app, &id).size[2] == 0.08 && app.object_view.refused.is_some(), "a box has a height");
        app.object_update(ObjectMessage::Typed(Field::Name(Lang::De), String::new()));
        assert!(object(&app, &id).name(Lang::De) == "Leuchte" && app.object_view.draft == Some((Field::Name(Lang::De), String::new())));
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
        assert_eq!(ObjectType { id: id.clone(), ..object(&app, &twin) }, object(&app, &id));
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
        // a fitting has no such fields
        let basin = app.library.object_types.iter().find(|t| t.group == ObjectGroup::Sanitary).unwrap().clone();
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.object_editor(app.theme.palette(), l, &basin));
        assert!(pane.find("Fire rating").is_err());
    }
}

pub mod online {
    #![allow(dead_code)]
    use suite_library::online::*;
    use crate::app::{App};
    use bim_library::lod::Lod;
    use bim_library::remote::{Index};
    use openaec_ui::Language;


    use bim_library::object::{ObjectGroup, ObjectType};

    use bim_library::{Library, Names};

    /// A place with one library of two objects: its index and its file, as they would be fetched.
    fn place() -> (String, String) {
        let mut library = Library { codes: bim_library::nlsfb::starter(), ..Library::default() };
        for (id, name) in [("nl.luminaire.led-panel-595-595", "LED panel 595 × 595"), ("nl.luminaire.recessed-spot-85", "recessed spot Ø85")] {
            let mut object = ObjectType::new(id, ObjectGroup::Luminaire, Names::same(name), [0.595, 0.595, 0.04]);
            object.lod = Lod::L300;
            library.add_object_type(object).unwrap();
        }
        let entry = bim_library::remote::entry(&library, "nl-objects-electrical", "ifcx/nl-objects-electrical.ifcx", Names::new("objecten elektra", "electrical objects", "x", "y"), "Luminaires.", "test");
        let index = Index { name: "Test library".into(), libraries: vec![entry] };
        (serde_json::to_string(&index).unwrap(), serde_json::to_string(&bim_library::ifcx::file(&library, "x.ifcx", "test", "2026-11-19T00:00:00Z")).unwrap())
    }

    #[test]
    fn a_library_of_the_index_is_added_to_the_project() {
        let (index, file) = place();
        let mut app = App::default();
        assert_eq!(app.online_tiles(app.theme.palette(), Language::English).len(), 1, "before the index: the tile that fetches it");
        // the index came back: its library shows, with what it holds
        let _ = app.online_update(OnlineMessage::Index(Ok(index)));
        let entry = app.online.index.as_ref().unwrap().entry("nl-objects-electrical").unwrap().clone();
        assert_eq!((holds(&entry, Language::English), levels(&entry)), ("objects 2".to_string(), "LOD 300: 2".to_string()));
        assert_eq!(app.online_tiles(app.theme.palette(), Language::English).len(), 2);
        let _ = app.online_update(OnlineMessage::Pick("nl-objects-electrical".into()));
        // its file came back: what the project lacks is added, once
        let before = app.library.object_types.len();
        let _ = app.online_update(OnlineMessage::Library("nl-objects-electrical".into(), Ok(file.clone())));
        assert_eq!((app.library.object_types.len(), app.online.added.clone()), (before + 2, Some(("nl-objects-electrical".to_string(), 2))));
        let _ = app.online_update(OnlineMessage::Library("nl-objects-electrical".into(), Ok(file)));
        assert_eq!((app.library.object_types.len(), app.online.added.clone().map(|a| a.1)), (before + 2, Some(0)));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.online_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Test library").is_ok() && pane.find("electrical objects").is_ok() && pane.find("LOD 300: 2").is_ok() && pane.find("Add to the project").is_ok());
    }

    #[test]
    fn what_does_not_come_back_or_is_no_library_is_said() {
        let mut app = App::default();
        let _ = app.online_update(OnlineMessage::Index(Err("no network".into())));
        assert_eq!((app.online.index.is_none(), app.online.failed.as_deref(), app.online.busy), (true, Some("no network"), false));
        let _ = app.online_update(OnlineMessage::Index(Ok("{\"libraries\": [{\"key\": \"a\", \"file\": \"../a.ifcx\", \"names\": {\"nl\": \"a\", \"en\": \"a\", \"de\": \"a\", \"fr\": \"a\"}, \"counts\": {}}]}".into())));
        assert!(app.online.index.is_none() && app.online.failed.is_some(), "an index that names a file outside its place is refused");
        let objects = app.library.object_types.len();
        let _ = app.online_update(OnlineMessage::Library("a".into(), Ok("not a library".into())));
        assert_eq!((app.library.object_types.len(), app.online.failed.is_some()), (objects, true));
        // a library the index does not have is not fetched
        let _ = app.online_update(OnlineMessage::Take("none".into()));
        assert!(!app.online.busy);
        assert_eq!(address("https://example.org/lib/", "ifcx/a.ifcx"), "https://example.org/lib/ifcx/a.ifcx");
        assert_eq!(fetch("http://example.org/index.json"), Err("only https addresses are fetched".into()));
    }
}

pub mod profiles {
    #![allow(dead_code)]
    use suite_library::profiles::*;
    use crate::app::ext::*;
    use suite_library::{LibrariesMessage, Shelf, Source};
    use crate::app::{App};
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
}

pub mod services {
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
        assert_eq!(per, [3, 5, 1, 1, 1]);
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
        let made = of(&app, &key);
        assert_eq!((made.name(Lang::En), made.sizes[3].wall, made.sizes[7].clone()), ("Copper tube, hard", 0.0012, Size::round("66.7", 66.7, 1.5)));
        assert_eq!((made.fittings.bend, made.fittings.joint, made.fittings.radius, made.fittings.tee), (BendStyle::Bent, Joint::Solder, 3.0, TeeStyle::Tee));
        assert!(app.service_view.draft.is_none() && app.service_view.refused.is_none());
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
}

pub mod standards {
    #![allow(dead_code)]
    use suite_library::standards::*;
    use crate::app::ext::*;
    use suite_library::{Category};
    use crate::app::{App};
    use bim_library::drawing::{self, Discipline, Origin, View};
    use bim_library::{Lang};
    use openaec_ui::Language;
    use serde_json::Value;



    #[test]
    fn a_kind_of_drawing_is_set_field_by_field() {
        let mut app = App::default();
        let plan = Setting::Kind("floor-plan".into());
        let _ = app.standard_update(StandardMessage::Pick(plan.clone()));
        // a name is taken as it is typed, in the language it is shown in
        let _ = app.standard_update(StandardMessage::Typed(Field::Name, "plattegrond BWK".into(), Lang::Nl));
        assert_eq!(app.standard.kind("floor-plan").unwrap().names.nl, "plattegrond BWK");
        assert_eq!(app.standard.kind("floor-plan").unwrap().names.en, "floor plan");
        // its usual scale is picked; a scale it is drawn at goes on and off
        let _ = app.standard_update(StandardMessage::Set(Field::Scale, "100".into()));
        assert_eq!(app.standard.kind("floor-plan").unwrap().scales, [100, 50]);
        let _ = app.standard_update(StandardMessage::Scale(200));
        let _ = app.standard_update(StandardMessage::Scale(50));
        assert_eq!(app.standard.kind("floor-plan").unwrap().scales, [100, 200]);
        // its pens, its view and its discipline are picked from the standard's own
        let _ = app.standard_update(StandardMessage::Set(Field::Cut, "0.7".into()));
        let _ = app.standard_update(StandardMessage::Set(Field::View, "ceiling-plan".into()));
        let _ = app.standard_update(StandardMessage::Set(Field::Discipline, "CON".into()));
        let _ = app.standard_update(StandardMessage::Hatched(false));
        let kind = app.standard.kind("floor-plan").unwrap();
        assert_eq!((kind.cut.as_str(), kind.view, kind.discipline, kind.hatched), ("0.7", View::CeilingPlan, Discipline::Structure, false));
        assert!(app.standard_view.refused.is_none());
        // what does not fit the standard is refused, and the standard stays as it was
        let _ = app.standard_update(StandardMessage::Set(Field::Cut, "3".into()));
        assert!(app.standard_view.refused.is_some());
        assert_eq!(app.standard.kind("floor-plan").unwrap().cut, "0.7");
        let _ = app.standard_update(StandardMessage::Scale(100));
        let _ = app.standard_update(StandardMessage::Scale(200));
        assert_eq!(app.standard.kind("floor-plan").unwrap().scales.len(), 1, "its last scale stays");
        assert_eq!(app.standard.check(), Ok(()));
    }

    #[test]
    fn a_pen_and_a_line_style_wait_for_enter() {
        let mut app = App::default();
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.25".into())));
        // half typed, a width is no number yet: nothing changes until Enter
        let _ = app.standard_update(StandardMessage::Typed(Field::Width, "0,".into(), Lang::Nl));
        assert_eq!(app.standard.pen("0.25").unwrap().width, 0.25);
        let _ = app.standard_update(StandardMessage::Typed(Field::Width, "0,3".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        let pen = app.standard.pen("0.25").unwrap();
        assert_eq!((pen.width, pen.names.nl.as_str()), (0.3, "0.3 mm"));
        assert!(app.standard_view.draft.is_none());
        // a width of nothing is refused and stays in its field
        let _ = app.standard_update(StandardMessage::Typed(Field::Width, "0".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert!(app.standard_view.refused.is_some() && app.standard_view.draft.is_some());
        assert_eq!(app.standard.pen("0.25").unwrap().width, 0.3);
        // a line style: dashes with their gaps; a dash alone is refused
        let _ = app.standard_update(StandardMessage::Pick(Setting::LinePattern("dashed".into())));
        let _ = app.standard_update(StandardMessage::Typed(Field::Dashes, "6 3".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert_eq!(app.standard.line_pattern("dashed").unwrap().dashes, [6.0, 3.0]);
        let _ = app.standard_update(StandardMessage::Typed(Field::Dashes, "6".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert_eq!(app.standard.line_pattern("dashed").unwrap().dashes, [6.0, 3.0]);
        let _ = app.standard_update(StandardMessage::Pick(Setting::TextStyle("2.5".into())));
        let _ = app.standard_update(StandardMessage::Typed(Field::Height, "3".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert_eq!(app.standard.text_style("2.5").unwrap().height, 3.0);
    }

    #[test]
    fn a_kind_of_ones_own_is_added_and_removed_and_the_standard_goes_with_the_project() {
        let mut app = App::default();
        let kinds = app.standard.kinds.len();
        let _ = app.standard_update(StandardMessage::AddKind);
        let Some(Setting::Kind(key)) = app.standard_view.picked.clone() else { panic!("the new kind is picked") };
        assert_eq!((app.standard.kinds.len(), app.standard.kind(&key).map(|k| k.origin)), (kinds + 1, Some(Origin::Own)));
        let _ = app.standard_update(StandardMessage::Typed(Field::Code, "KZS".into(), Lang::Nl));
        assert_eq!(app.standard.check(), Ok(()));
        // the standard's nodes among a file's nodes come back as the project's standard
        let mut nodes = vec![serde_json::json!({"path": "wall", "attributes": {"bsi::ifc::class": {"code": "IfcWall"}}})];
        nodes.extend(drawing::nodes(&app.standard));
        let held = drawing::held(&nodes).expect("the file holds a standard");
        assert_eq!(held.len(), nodes.len() - 1);
        let mut other = App::default();
        other.adopt_standard(&Value::Array(held));
        assert_eq!(other.standard, app.standard);
        assert_eq!(other.standard.kind(&key).map(|k| k.code.as_str()), Some("KZS"));
        // a file without one leaves the project's standard alone
        assert!(drawing::held(&nodes[..1]).is_none());
        let _ = app.standard_update(StandardMessage::Remove);
        assert_eq!((app.standard.kinds.len(), app.standard_view.picked.is_none()), (kinds, true));
    }

    #[test]
    fn settings_are_added_and_removed_unless_a_kind_uses_them() {
        let mut app = App::default();
        // a scale more, typed with or without "1:"; it takes its place in the order
        let _ = app.standard_update(StandardMessage::ScaleTyped("1:25".into()));
        let _ = app.standard_update(StandardMessage::AddScale);
        assert_eq!(app.standard.scales, [1, 2, 5, 10, 20, 25, 50, 100, 200, 500, 1000]);
        assert_eq!(app.standard_view.picked, Some(Setting::Scale(25)));
        let _ = app.standard_update(StandardMessage::ScaleTyped("25".into()));
        let _ = app.standard_update(StandardMessage::AddScale);
        assert!(app.standard_view.refused.is_some(), "it is there already");
        // no kind is drawn at it: it can go again; 1:50 cannot, floor plans are drawn at it
        let _ = app.standard_update(StandardMessage::Pick(Setting::Scale(25)));
        let _ = app.standard_update(StandardMessage::Remove);
        assert!(!app.standard.scales.contains(&25) && app.standard_view.picked.is_none());
        let _ = app.standard_update(StandardMessage::Pick(Setting::Scale(50)));
        let _ = app.standard_update(StandardMessage::Remove);
        assert!(app.standard.scales.contains(&50) && app.standard_view.refused.is_some());
        // a line style, a pen and a text style more: each is picked, to be set
        let (styles, pens, texts) = (app.standard.line_patterns.len(), app.standard.pens.len(), app.standard.text_styles.len());
        let _ = app.standard_update(StandardMessage::Add(Part::LinePattern));
        assert_eq!(app.standard_view.picked, Some(Setting::LinePattern("pattern-1".into())));
        let _ = app.standard_update(StandardMessage::Typed(Field::Name, "erfgrens".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Add(Part::Pen));
        let _ = app.standard_update(StandardMessage::Typed(Field::Width, "1.4".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        let _ = app.standard_update(StandardMessage::Add(Part::TextStyle));
        assert_eq!((app.standard.line_patterns.len(), app.standard.pens.len(), app.standard.text_styles.len()), (styles + 1, pens + 1, texts + 1));
        assert_eq!((app.standard.line_pattern("pattern-1").unwrap().names.nl.as_str(), app.standard.pen("pen-1").unwrap().width), ("erfgrens", 1.4));
        assert_eq!(app.standard.check(), Ok(()));
        // the new pen goes again; the pen floor plans are cut with does not
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("pen-1".into())));
        let _ = app.standard_update(StandardMessage::Remove);
        assert_eq!(app.standard.pens.len(), pens);
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.5".into())));
        let _ = app.standard_update(StandardMessage::Remove);
        assert!(app.standard.pen("0.5").is_some() && app.standard_view.refused.is_some());
    }

    #[test]
    fn a_line_style_is_a_pen_a_pattern_and_a_colour_and_a_pen_has_widths_at_scales() {
        let mut app = App::default();
        let _ = app.standard_update(StandardMessage::Pick(Setting::LineStyle("hidden".into())));
        let _ = app.standard_update(StandardMessage::Set(Field::Pen, "0.25".into()));
        let _ = app.standard_update(StandardMessage::Set(Field::Pattern, "dotted".into()));
        let _ = app.standard_update(StandardMessage::Typed(Field::Colour, "#ff00".into(), Lang::Nl));
        assert!(app.standard.line_style("hidden").unwrap().colour.is_none(), "half typed, a colour waits for Enter");
        let _ = app.standard_update(StandardMessage::Typed(Field::Colour, "#ff0000".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        let style = app.standard.line_style("hidden").unwrap();
        assert_eq!((style.pen.as_str(), style.pattern.as_str(), style.colour), ("0.25", "dotted", Some([255, 0, 0])));
        assert_eq!(app.standard.drawn("hidden", 50).map(|d| (d.width, d.dashes.len(), d.colour)), Some((0.25, 2, Some([255, 0, 0]))));
        // nothing typed is no colour of its own; what is no colour is refused
        let _ = app.standard_update(StandardMessage::Typed(Field::Colour, "red".into(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert!(app.standard_view.refused.is_some() && app.standard.line_style("hidden").unwrap().colour.is_some());
        let _ = app.standard_update(StandardMessage::Typed(Field::Colour, String::new(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert!(app.standard_view.refused.is_none() && app.standard.line_style("hidden").unwrap().colour.is_none());
        // a pen the standard does not have is refused
        let _ = app.standard_update(StandardMessage::Set(Field::Pen, "3".into()));
        assert!(app.standard_view.refused.is_some());
        assert_eq!(app.standard.line_style("hidden").unwrap().pen, "0.25");
        // one more: drawn with the first pen and pattern until they are picked, named as typed
        let styles = app.standard.line_styles.len();
        let _ = app.standard_update(StandardMessage::Add(Part::LineStyle));
        assert_eq!(app.standard_view.picked, Some(Setting::LineStyle("line-1".into())));
        let _ = app.standard_update(StandardMessage::Typed(Field::Name, "brandscheiding".into(), Lang::Nl));
        let made = app.standard.line_style("line-1").unwrap();
        assert_eq!((made.names.nl.as_str(), made.pen.as_str(), made.pattern.as_str()), ("brandscheiding", "0.13", "continuous"));
        assert_eq!(app.standard.check(), Ok(()));
        let _ = app.standard_update(StandardMessage::Remove);
        assert_eq!(app.standard.line_styles.len(), styles);
        // a pattern and a pen a line style is drawn with stay
        let _ = app.standard_update(StandardMessage::Pick(Setting::LinePattern("long-double-short".into())));
        let _ = app.standard_update(StandardMessage::Remove);
        assert!(app.standard.line_pattern("long-double-short").is_some() && app.standard_view.refused.is_some());
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.13".into())));
        let _ = app.standard_update(StandardMessage::Remove);
        assert!(app.standard.pen("0.13").is_some() && app.standard_view.refused.is_some());
        // no kind and no style uses the widest pen: it goes
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("2".into())));
        let _ = app.standard_update(StandardMessage::Remove);
        assert!(app.standard.pen("2").is_none());
        // a pen's widths at scales, typed with or without "1:"
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.5".into())));
        let _ = app.standard_update(StandardMessage::Typed(Field::Scaled, "1:100=0,35 200=0.25".into(), Lang::Nl));
        assert!(app.standard.pen("0.5").unwrap().at.is_empty());
        let _ = app.standard_update(StandardMessage::Done);
        let pen = app.standard.pen("0.5").unwrap();
        assert_eq!((pen.width_at(50), pen.width_at(100), pen.width_at(200), pen.width_at(500)), (0.35, 0.35, 0.25, 0.25));
        assert_eq!(scaled_text(&pen.at), "100=0.35 200=0.25");
        for bad in ["100", "x=0.3", "100=0"] {
            let _ = app.standard_update(StandardMessage::Typed(Field::Scaled, bad.into(), Lang::Nl));
            let _ = app.standard_update(StandardMessage::Done);
            assert!(app.standard_view.refused.is_some(), "{bad}");
        }
        assert_eq!(app.standard.pen("0.5").unwrap().at.len(), 2);
        let _ = app.standard_update(StandardMessage::Typed(Field::Scaled, String::new(), Lang::Nl));
        let _ = app.standard_update(StandardMessage::Done);
        assert!(app.standard.pen("0.5").unwrap().at.is_empty());
    }

    #[test]
    fn autocad_linetypes_are_read_into_the_line_patterns() {
        let mut app = App::default();
        let patterns = app.standard.line_patterns.len();
        let lin = "*CENTER,Center ____ _ ____\nA,31.75,-6.35,6.35,-6.35\n*HIDDEN,Hidden __ __ __\nA,6.35,-3.175\n*DASHED,Dashed __ __\nA,12.7,-6.35\n";
        // none picked: nothing happens
        let _ = app.standard_update(StandardMessage::LinRead(None));
        assert_eq!(app.standard.line_patterns.len(), patterns);
        // the ones the standard does not have yet come in; "dashed" it has
        let _ = app.standard_update(StandardMessage::LinRead(Some(Ok(lin.to_string()))));
        assert_eq!((app.standard.line_patterns.len(), app.standard_view.lin.as_deref()), (patterns + 2, Some("2")));
        assert_eq!(app.standard.line_pattern("hidden").map(|p| p.dashes.clone()), Some(vec![25.4, 12.7]));
        assert_eq!(app.standard.line_pattern("dashed").unwrap().dashes, [12.0, 3.0]);
        assert_eq!(app.standard.check(), Ok(()));
        // read again, none is new
        let _ = app.standard_update(StandardMessage::LinRead(Some(Ok(lin.to_string()))));
        assert_eq!((app.standard.line_patterns.len(), app.standard_view.lin.as_deref()), (patterns + 2, Some("0")));
        // a file that could not be read says why; a file written says its name
        let _ = app.standard_update(StandardMessage::LinRead(Some(Err("no text".into()))));
        assert_eq!(app.standard_view.refused.as_deref(), Some("no text"));
        let _ = app.standard_update(StandardMessage::LinSaved(Some(Ok("office.lin".into()))));
        assert_eq!((app.standard_view.refused.as_deref(), app.standard_view.lin.as_deref()), (None, Some("office.lin")));
        // a picked pattern's pane says what came of the file
        let _ = app.standard_update(StandardMessage::Pick(Setting::LinePattern("center".into())));
        let _ = app.standard_update(StandardMessage::LinSaved(Some(Ok("office.lin".into()))));
        let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Dashes and gaps").is_ok() && pane.find("AutoCAD linetypes: office.lin").is_ok());
    }

    #[test]
    fn the_page_lists_the_line_styles_and_the_pane_shows_their_fields() {
        let mut app = App::default();
        use suite_library::{Country, LibrariesMessage};
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
        let _ = app.libraries_update(LibrariesMessage::Category(Category::LineStyles));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 1200.0), app.libraries_page(app.theme.palette(), Language::English));
            assert!(page.find("Line styles").is_ok() && page.find("hidden line").is_ok() && page.find("0.18 mm · dashed · Kinds of drawing: 21").is_ok() && page.find("0.5 mm · continuous · Kinds of drawing: 0").is_ok() && page.find("+ Line style").is_ok());
        }
        let _ = app.libraries_update(LibrariesMessage::Category(Category::LinePatterns));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 1600.0), app.libraries_page(app.theme.palette(), Language::English));
            assert!(page.find("long-dashed short-dashed").is_ok() && page.find("Read AutoCAD linetypes (.lin)").is_ok() && page.find("Save as AutoCAD linetypes (.lin)").is_ok());
        }
        let _ = app.standard_update(StandardMessage::Pick(Setting::LineStyle("centre".into())));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
            assert!(pane.find("centre line").is_ok() && pane.find("Line weight").is_ok() && pane.find("Line pattern").is_ok() && pane.find("Colour").is_ok());
        }
        let _ = app.standard_update(StandardMessage::Pick(Setting::Pen("0.5".into())));
        let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
        assert!(pane.find("At a scale").is_ok());
    }

    #[test]
    fn the_page_lists_the_kinds_and_the_pane_shows_the_fields_of_the_picked_one() {
        let mut app = App::default();
        use suite_library::{Country, LibrariesMessage};
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
        {
            // the Netherlands shows its kinds of drawing first, a tile each, and one to make another
            let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 1800.0), app.libraries_page(app.theme.palette(), Language::English));
            assert!(page.find("Kinds of drawing").is_ok() && page.find("Country · Netherlands · 21").is_ok() && page.find("pile plan").is_ok());
            assert!(page.find("PLG · CON · 1:100").is_ok() && page.find("+ Kind of drawing").is_ok() && page.find("First sheet: 300").is_ok());
        }
        let _ = app.libraries_update(LibrariesMessage::Category(Category::LinePatterns));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 900.0), app.libraries_page(app.theme.palette(), Language::English));
            assert!(page.find("Line patterns").is_ok() && page.find("long-dashed dotted").is_ok() && page.find("+ Line pattern").is_ok());
        }
        let _ = app.libraries_update(LibrariesMessage::Category(Category::Scales));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1300.0, 900.0), app.libraries_page(app.theme.palette(), Language::English));
            assert!(page.find("Scale 1:50").is_ok() && page.find("A scale more: 1:25").is_ok());
        }
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Pick a kind of drawing or a setting on the page to set it up.").is_ok());
        }
        let _ = app.standard_update(StandardMessage::Pick(Setting::Kind("pile-plan".into())));
        let mut pane = crate::app::test_ui_of(iced::Size::new(320.0, 700.0), app.standard_pane(app.theme.palette(), Language::English));
        assert!(pane.find("Drawn at").is_ok() && pane.find("from the template").is_ok());
    }
}

pub mod systems {
    #![allow(dead_code)]
    use suite_library::systems::*;
    use crate::app::ext::*;
    use suite_library::{Category, Shelf};
    use crate::app::{App, Message};
    use bim_library::{Corner, Framing, Library, LibraryError, Members, Panels, Pattern, SystemGroup, SystemType};
    use openaec_ui::Language;

    use suite_library::{LibrariesMessage, Source};


    use bim_library::Lang;

    fn picked(app: &App) -> SystemType {
        app.library.system_type(app.system_view.picked.as_deref().expect("a type is picked")).expect("the picked type is in the library").clone()
    }

    fn typed(app: &mut App, part: Part, size: Size, text: &str) {
        let _ = app.system_update(SystemMessage::Typed(part, size, text.into()));
        let _ = app.system_update(SystemMessage::Done);
    }

    #[test]
    fn a_system_is_set_by_its_grid_its_members_and_its_panels() {
        let mut app = App::default();
        let curtain_walls = app.library.system_types_of(SystemGroup::CurtainWall).count();
        // a curtain wall more: the general library's first, picked to be edited
        let _ = app.system_update(SystemMessage::Add);
        let id = app.system_view.picked.clone().expect("the new type is picked");
        assert_eq!((id.as_str(), app.library.system_types_of(SystemGroup::CurtainWall).count()), ("own.curtain-wall.1", curtain_walls + 1));
        let recipe = Library::starter().system_types_of(SystemGroup::CurtainWall).next().unwrap().clone();
        assert_eq!(picked(&app), SystemType { id: id.clone(), ..recipe });
        // its grid, typed in millimetres and taken at Enter; its name follows
        let _ = app.system_update(SystemMessage::Typed(Part::Face, Size::Bay, "1200".into()));
        assert_eq!(picked(&app).grid.bay, 1.5, "not before Enter");
        let _ = app.system_update(SystemMessage::Done);
        typed(&mut app, Part::Face, Size::Row, "2400");
        assert_eq!((picked(&app).grid.bay, picked(&app).grid.row, app.system_view.draft.clone()), (1.2, 2.4, None));
        assert_eq!(app.library.system_name(&id, Lang::Nl).as_deref(), Some("Vliesgevel aluminium 50×150 h.o.h. 1200"));
        // its members and its panels: a material and sizes
        let _ = app.system_update(SystemMessage::MemberMaterial(Part::Face, "timber".into()));
        typed(&mut app, Part::Face, Size::Width, "70");
        typed(&mut app, Part::Face, Size::Depth, "160");
        let _ = app.system_update(SystemMessage::PanelMaterial(Part::Face, "hpl".into()));
        typed(&mut app, Part::Face, Size::Thickness, "8,5");
        let t = picked(&app);
        assert_eq!((t.members.clone(), t.panels.clone()), (Members::new(0.07, 0.16, "timber"), Panels::new("hpl", 0.0085)));
        assert_eq!(app.library.system_name(&id, Lang::En).as_deref(), Some("Curtain wall timber 70×160 c/c 1200"));
        // its pattern and its corners
        let _ = app.system_update(SystemMessage::Pattern(Part::Face, Pattern::RunningBond));
        let _ = app.system_update(SystemMessage::Corners(Corner::Mitre));
        assert_eq!((picked(&app).grid.pattern, picked(&app).corners), (Pattern::RunningBond, Corner::Mitre));
        // what does not check is refused and stays typed: a bay narrower than the members, a
        // thickness of nothing, a material the library lacks, what is no number
        typed(&mut app, Part::Face, Size::Bay, "50");
        assert_eq!((picked(&app).grid.bay, app.system_view.refused.clone(), app.system_view.draft.clone()), (1.2, Some(LibraryError::BadGrid.to_string()), Some((Part::Face, Size::Bay, "50".to_string()))));
        typed(&mut app, Part::Face, Size::Thickness, "0");
        typed(&mut app, Part::Face, Size::Depth, "diep");
        let _ = app.system_update(SystemMessage::PanelMaterial(Part::Face, "unobtainium".into()));
        assert_eq!((picked(&app).panels, picked(&app).members.depth), (Panels::new("hpl", 0.0085), 0.16));
        assert!(app.system_view.refused.is_some());
        // a change that is taken takes the remark away
        typed(&mut app, Part::Face, Size::Bay, "900");
        assert_eq!((picked(&app).grid.bay, app.system_view.refused.clone()), (0.9, None));
        // a copy to change, and the type gone again
        let _ = app.system_update(SystemMessage::Duplicate);
        let copy = app.system_view.picked.clone().unwrap();
        assert_eq!((copy.as_str(), picked(&app)), ("own.curtain-wall.2", SystemType { id: copy.clone(), ..app.library.system_type(&id).unwrap().clone() }));
        let _ = app.system_update(SystemMessage::Remove);
        assert!(app.library.system_type(&copy).is_none() && app.system_view.picked.is_none() && app.library.system_type(&id).is_some());
        assert_eq!(app.system_view.shown(), SystemGroup::CurtainWall);
    }

    #[test]
    fn a_frame_is_set_by_its_plates_its_header_and_its_units() {
        let mut app = App::default();
        let _ = app.system_update(SystemMessage::Pick("system.timber-frame-140".into()));
        assert_eq!((app.system_view.shown(), picked(&app).members.framing), (SystemGroup::TimberFrame, Some(Framing::PLATES.with_unit(3.3))));
        // a double top plate, a header of 240, units of 6 m; left empty, a frame in one piece
        let _ = app.system_update(SystemMessage::Plates(Part::Face, true, 2));
        typed(&mut app, Part::Face, Size::Header, "240");
        typed(&mut app, Part::Face, Size::Unit, "6000");
        assert_eq!(picked(&app).members.framing, Some(Framing { bottom_plates: 1, top_plates: 2, header: 0.24, unit: Some(6.0), ..Framing::PLATES }));
        // its top plates between the end studs instead of over them, and back
        let _ = app.system_update(SystemMessage::TopBetween(Part::Face, true));
        assert!(picked(&app).members.framing.unwrap().top_between);
        let _ = app.system_update(SystemMessage::TopBetween(Part::Face, false));
        typed(&mut app, Part::Face, Size::Unit, " ");
        assert_eq!(picked(&app).members.framing.unwrap().unit, None);
        // members on the grid's lines have no framing; framed again, plates of one
        let _ = app.system_update(SystemMessage::Members(Part::Face, Lie::Grid));
        assert_eq!(picked(&app).members.framing, None);
        typed(&mut app, Part::Face, Size::Header, "300");
        assert_eq!(picked(&app).members.framing, None, "no header without a frame");
        let _ = app.system_update(SystemMessage::Members(Part::Face, Lie::Framed));
        assert_eq!(picked(&app).members.framing, Some(Framing::PLATES));
        // a face always has members
        let _ = app.system_update(SystemMessage::Members(Part::Face, Lie::None));
        assert_eq!(picked(&app).members.framing, Some(Framing::PLATES));
        // a layer of boards gets battens: the face's timber and width, as deep as its boards;
        // framed, they take the face's framing
        let plywood = Part::Layer(1);
        let _ = app.system_update(SystemMessage::Members(plywood, Lie::Grid));
        assert_eq!(picked(&app).layers[1].members, Some(Members::new(0.038, 0.018, "timber")));
        let _ = app.system_update(SystemMessage::Members(plywood, Lie::Framed));
        assert_eq!(picked(&app).layers[1].members, Some(Members::new(0.038, 0.018, "timber").framed(Framing::PLATES)));
        let _ = app.system_update(SystemMessage::Plates(plywood, false, 2));
        assert_eq!(picked(&app).layers[1].members.as_ref().and_then(|m| m.framing).map(|f| (f.bottom_plates, f.top_plates)), Some((2, 1)));
        let _ = app.system_update(SystemMessage::Members(plywood, Lie::None));
        assert_eq!(picked(&app).layers[1].members, None);
    }

    #[test]
    fn the_layers_of_a_system_are_changed_moved_added_and_removed() {
        let mut app = App::default();
        let _ = app.system_update(SystemMessage::Pick("system.timber-frame-140".into()));
        let across = |app: &App| -> Vec<String> {
            let t = picked(app);
            t.sequence().into_iter().map(|part| part.map_or("frame".to_string(), |k| t.layers[k].panels.material.clone())).collect()
        };
        assert_eq!(across(&app), ["breather-membrane", "frame", "plywood", "vapour-control-membrane", "mineral-wool", "gypsum-board"]);
        let before = picked(&app);
        // deeper studs: the layers stay against the frame and against one another
        typed(&mut app, Part::Face, Size::Depth, "184");
        typed(&mut app, Part::Face, Size::Thickness, "184");
        let t = picked(&app);
        assert!(t.closed_up());
        assert!((t.layers[0].offset - (0.092 + 0.00025)).abs() < 1e-12 && (t.layers[1].offset + (0.092 + 0.009)).abs() < 1e-12);
        // (named as the library's own 184 frame is: the later of the two is told apart)
        assert_eq!(app.library.system_name(&t.id, Lang::Nl).as_deref(), Some("Houtskeletbouw 38×184 h.o.h. 600"));
        assert_eq!(app.library.system_name("system.timber-frame-184", Lang::Nl).as_deref(), Some("Houtskeletbouw 38×184 h.o.h. 600 (2)"));
        // thicker plywood: what lies inside it moves in
        typed(&mut app, Part::Layer(1), Size::Thickness, "22");
        let t = picked(&app);
        assert!(t.closed_up() && (t.layers[4].offset - (before.layers[4].offset - 0.022 - 0.004)).abs() < 1e-12, "{}", t.layers[4].offset);
        // a layer's material and its boards' grid
        let _ = app.system_update(SystemMessage::PanelMaterial(Part::Layer(4), "plywood".into()));
        typed(&mut app, Part::Layer(4), Size::Bay, "1220");
        assert_eq!((picked(&app).layers[4].panels.material.as_str(), picked(&app).layers[4].grid.bay), ("plywood", 1.22));
        // moved: the plywood out past the frame, under the membrane
        let _ = app.system_update(SystemMessage::Move(1, true));
        assert_eq!(across(&app), ["breather-membrane", "plywood", "frame", "vapour-control-membrane", "mineral-wool", "plywood"]);
        assert!(picked(&app).closed_up());
        // a second board inside: like the innermost, against it, and open to be edited
        let _ = app.system_update(SystemMessage::AddLayer(false));
        let t = picked(&app);
        assert_eq!((t.layers.len(), app.system_view.part, t.layers[5].panels.clone()), (6, Part::Layer(5), t.layers[4].panels.clone()));
        assert!(t.closed_up() && t.sequence().last() == Some(&Some(5)));
        // a layer's distance from the face is taken as typed and leaves room; closing up lays
        // the layers against one another again
        typed(&mut app, Part::Layer(5), Size::Offset, "-400");
        assert_eq!((picked(&app).layers[5].offset, picked(&app).closed_up(), picked(&app).layers[4].offset), (-0.4, false, t.layers[4].offset));
        let _ = app.system_update(SystemMessage::CloseUp);
        assert_eq!(picked(&app).layers, t.layers);
        assert!(picked(&app).closed_up());
        // a layer away: the part that was open follows its layer, or is the face
        let _ = app.system_update(SystemMessage::RemoveLayer(2));
        assert_eq!((picked(&app).layers.len(), app.system_view.part), (5, Part::Layer(4)));
        let _ = app.system_update(SystemMessage::RemoveLayer(4));
        assert_eq!((picked(&app).layers.len(), app.system_view.part), (4, Part::Face));
        assert!(picked(&app).closed_up() && picked(&app).check(&app.library.materials).is_ok());
    }

    #[test]
    fn a_floor_or_a_ceiling_lies_and_the_other_groups_stand() {
        let mut app = App::default();
        let _ = app.system_update(SystemMessage::Pick("system.cladding-hpl-1200x3000".into()));
        assert_eq!(picked(&app).lying, None);
        // a ceiling of it: it lies where the general library's ceiling does, and is a covering
        let _ = app.system_update(SystemMessage::Group(SystemGroup::Ceiling));
        assert_eq!((picked(&app).group, picked(&app).lying, picked(&app).group.ifc_type(), app.system_view.shown()), (SystemGroup::Ceiling, Some(2.6), ("IfcCoveringType", "CEILING"), SystemGroup::Ceiling));
        typed(&mut app, Part::Face, Size::Lying, "2400");
        assert_eq!(picked(&app).lying, Some(2.4));
        // a floor keeps the height it lay at; cladding again stands
        let _ = app.system_update(SystemMessage::Group(SystemGroup::Floor));
        assert_eq!(picked(&app).lying, Some(2.4));
        let _ = app.system_update(SystemMessage::Group(SystemGroup::Cladding));
        assert_eq!((picked(&app).group, picked(&app).lying), (SystemGroup::Cladding, None));
        typed(&mut app, Part::Face, Size::Lying, "2400");
        assert_eq!(picked(&app).lying, None, "a standing type lies nowhere");
    }

    #[test]
    fn a_system_of_another_library_is_edited_as_a_copy_in_the_project() {
        let mut app = App::default();
        // a library with a type and a material the project lacks
        let mut from = Library::default();
        from.add_material(bim_library::Material::new("reed", bim_library::Names::same("riet"), bim_library::HatchKind::Generic, [190, 170, 110])).unwrap();
        from.add_material(app.library.material("timber").unwrap().clone()).unwrap();
        let thatch = SystemType { id: "system.thatch".into(), panels: Panels::new("reed", 0.3), ..Library::starter().system_type("system.cladding-timber-boards-140").unwrap().clone() };
        from.add_system_type(thatch.clone()).unwrap();
        assert_eq!(copy(&mut app.library, &from, "system.thatch").as_deref(), Ok("own.cladding.1"));
        assert_eq!(app.library.system_type("own.cladding.1"), Some(&SystemType { id: "own.cladding.1".into(), ..thatch }));
        assert!(app.library.material("reed").is_some());
        // from a search: the copy is picked on the project's page, its group shown
        let _ = app.libraries_update(LibrariesMessage::Search("kanaalplaat".into()));
        let _ = app.system_update(SystemMessage::Copy(Shelf::General, "system.hollow-core-200".into()));
        assert_eq!((app.system_view.picked.as_deref(), app.system_view.shown()), (Some("own.floor.1"), SystemGroup::Floor));
        assert_eq!((app.libraries.source, app.libraries.query.as_str()), (Source::Project, ""));
        // the right pane edits what was picked last
        let _ = app.material_update(suite_library::materials::MaterialMessage::Pick("steel".into()));
        assert_eq!((app.material_view.picked.as_deref(), app.system_view.picked.clone()), (Some("steel"), None));
        let _ = app.system_update(SystemMessage::Pick("own.floor.1".into()));
        assert_eq!((app.material_view.picked.clone(), app.buildup_view.picked.clone(), app.profile_view.picked.clone()), (None, None, None));
    }

    #[test]
    fn the_project_page_lists_the_systems_and_the_pane_edits_the_picked_one() {
        let mut app = App::default();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let _ = app.system_update(SystemMessage::Open(SystemGroup::TimberFrame));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), l));
            assert!(page.find("Timber frames").is_ok() && page.find("+ System").is_ok() && page.find("Timber frame 38×140 c/c 600").is_ok() && page.find("216.2 mm · IfcWallType").is_ok());
        }
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.system_pane(app.theme.palette(), l));
            assert!(pane.find("Pick a system on the page to edit it.").is_ok());
        }
        let _ = app.system_update(SystemMessage::Pick("system.timber-frame-140".into()));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.system_pane(app.theme.palette(), l));
            assert!(pane.find("IfcWallType · STANDARD").is_ok() && pane.find("Section, exterior side up").is_ok() && pane.find("Parts from the exterior in").is_ok());
            // its parts, the face open: its frame's fields
            assert!(pane.find("The face: mineral wool 140").is_ok() && pane.find("plywood 18").is_ok() && pane.find("mineral wool 45 + timber 45×45").is_ok());
            assert!(pane.find("Bottom plates").is_ok() && pane.find("Prefab units up to (empty: in one piece)").is_ok());
            assert!(pane.find("The layers lie against one another.").is_ok() && pane.find("+ Layer inside").is_ok() && pane.find("Duplicate").is_ok());
            assert!(pane.find("Centre of the layer from the face (+ is exterior)").is_err());
        }
        // a layer opened shows its own fields; one pulled away is told of
        let _ = app.system_update(SystemMessage::Part(Part::Layer(1)));
        typed(&mut app, Part::Layer(1), Size::Offset, "-120");
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.system_pane(app.theme.palette(), l));
            assert!(pane.find("Centre of the layer from the face (+ is exterior)").is_ok() && pane.find("Bottom plates").is_err());
            assert!(pane.find("There is room between the layers, or they overlap.").is_ok() && pane.find("Close up").is_ok());
        }
        // a click in the pane or on the page does what it says
        let click = |app: &mut App, in_pane: bool, label: &str| {
            let messages: Vec<Message> = {
                let palette = app.theme.palette();
                let part = if in_pane { app.system_pane(palette, l) } else { app.libraries_page(palette, l) };
                let mut ui = crate::app::test_ui_of(iced::Size::new(if in_pane { 340.0 } else { 1200.0 }, 1400.0), part);
                ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
                ui.into_messages().collect()
            };
            for message in messages {
                let _ = app.update(message);
            }
        };
        click(&mut app, true, "Close up");
        assert!(picked(&app).closed_up());
        click(&mut app, true, "+ Layer inside");
        assert_eq!((picked(&app).layers.len(), app.system_view.part), (6, Part::Layer(5)));
        click(&mut app, true, "The face: mineral wool 140");
        assert_eq!(app.system_view.part, Part::Face);
        click(&mut app, false, "Timber frame 38×184 c/c 600");
        assert_eq!(app.system_view.picked.as_deref(), Some("system.timber-frame-184"));
        // another group shows its own tiles, with nothing picked
        let _ = app.update(Message::Libraries(LibrariesMessage::Category(Category::Systems(SystemGroup::Masonry))));
        assert_eq!((app.system_view.shown(), app.system_view.picked.clone()), (SystemGroup::Masonry, None));
        click(&mut app, false, "Brickwork 100 220×62.5 stretcher bond");
        assert_eq!(app.system_view.picked.as_deref(), Some("system.masonry-waal-stretcher"));
    }

    #[test]
    fn a_system_type_says_what_a_delivery_asks_in_its_editor() {
        let mut app = App::default();
        let id = app.library.system_types.iter().find(|t| t.group == SystemGroup::TimberFrame).unwrap().id.clone();
        let _ = app.system_update(SystemMessage::Pick(id.clone()));
        let of = |app: &App| app.library.system_type(&id).unwrap().clone();
        assert_eq!((of(&app).load_bearing(), of(&app).delivery.is_empty()), (None, true));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 3000.0), app.system_pane(app.theme.palette(), Language::English));
            assert!(pane.find("Loadbearing").is_ok() && pane.find("External").is_ok() && pane.find("Fire rating").is_ok());
        }
        let _ = app.system_update(SystemMessage::Bearing(Some(true)));
        let _ = app.system_update(SystemMessage::External(Some(false)));
        let _ = app.system_update(SystemMessage::FireRating(" REI 60 ".into()));
        let frame = of(&app);
        assert_eq!((frame.load_bearing(), frame.is_external(), frame.delivery.fire_rating.as_deref()), (Some(true), false, Some("REI 60")));
        let _ = app.system_update(SystemMessage::Bearing(None));
        let _ = app.system_update(SystemMessage::External(None));
        let _ = app.system_update(SystemMessage::FireRating("".into()));
        assert!(of(&app).delivery.is_empty());
    }
}

pub mod view_templates {
    #![allow(dead_code)]
    use suite_library::view_templates::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use bim_library::annotate::Described;
    use bim_library::template::{Detail, Phase};
    use openaec_ui::Language;


    #[test]
    fn the_page_shows_the_view_templates_and_the_pane_the_picked_one() {
        let mut app = App::default();
        let p = app.theme.palette();
        assert_eq!(app.view_template_tiles(p, Language::English, &app.library).len(), 45);
        app.view_template_update(ViewTemplateMessage::Pick("floor-plan-ov-100".into()));
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.view_template_pane(p, Language::English, &app.library));
        assert!(pane.find("floor plan OV 1:100").is_ok() && pane.find("Phase: building permit (OV)").is_ok() && pane.find("Dimensions: yes · Levels: yes").is_ok());
        assert!(pane.find("Drawing set: architectural floor plan 1:100").is_ok() && pane.find("Preview: how elements are drawn").is_ok());
        assert!(pane.find("IfcDuctSegment: not shown").is_ok() && pane.find("IfcWall: one hatch · hatched").is_ok());
    }

    #[test]
    fn a_change_of_a_template_shows_in_the_sample_building_beside_it() {
        use bim_library::drawing::View;
        use bim_library::template::Look;
        let app = App::default();
        let samples = |template: &bim_library::template::ViewTemplate| {
            let on = template.on.as_deref().map_or(Vec::new(), |on| app.library.template_pile(on));
            app.template_samples(&std::iter::once(template).chain(on).collect::<Vec<_>>())
        };
        // a floor plan is drawn for a floor plan's template, at its scale, with its walls hatched
        let mut template = app.library.template_known("floor-plan-do-50").or_else(|| app.library.template_known("floor-plan-ov-100")).expect("a template of floor plans").clone();
        let first = samples(&template);
        let [plan] = &first[..] else { panic!("{} samples", first.len()) };
        assert_eq!((plan.view, plan.scale), (View::Plan, f64::from(template.scale)));
        assert!(!plan.cut.segments.is_empty() || !plan.cut.inked.is_empty());
        assert!(plan.cut.fills.iter().any(|fill| fill.look.is_some()));
        // the walls taken out: nothing of them is left
        let walls = |sample: &crate::app::drawings::template_sample::Sample| sample.cut.fills.len();
        let before = walls(plan);
        template.add_rule(bim_library::Names::same("no walls"));
        let rule = template.rules.last_mut().expect("the rule added");
        rule.filter.classes = vec!["IfcWall".into()];
        rule.look = Look { hidden: true, ..Look::default() };
        let key = rule.key.clone();
        while template.rules.first().is_some_and(|first| first.key != key) {
            template.move_rule(&key, true);
        }
        let without = samples(&template);
        assert!(walls(&without[0]) < before, "{} of {before}", walls(&without[0]));
        // in halftone instead: drawn, but faint
        template.rules[0].look = Look { faint: true, ..Look::default() };
        let faint = samples(&template);
        assert!(faint[0].cut.fills.iter().any(|fill| fill.faint) || !faint[0].cut.faint_segments.is_empty());
        // one for every kind of drawing shows both
        let general = app.library.template_known("general").expect("the general template").clone();
        assert_eq!(samples(&general).iter().map(|s| s.view).collect::<Vec<_>>(), [View::Plan, View::Section]);
    }

    #[test]
    fn a_template_of_the_project_is_changed_and_one_of_a_library_is_copied() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let p = app.theme.palette();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "floor-plan-do-100".to_string();
        app.view_template_update(ViewTemplateMessage::Pick(key.clone()));
        let of = |app: &App, key: &str| app.library.view_template(key).cloned().expect("the template");
        let wall = |app: &App, key: &str| look_line(&of(app, key).look(&Described { class: "IfcWall".into(), ..Described::default() }), l);
        assert_eq!(wall(&app, &key), "one hatch · hatched");
        // its name, scale and phase; what is no scale changes nothing
        app.view_template_update(ViewTemplateMessage::Typed(Field::Name, " Plan of the office ".into()));
        app.view_template_update(ViewTemplateMessage::Typed(Field::Scale, "1:50".into()));
        app.view_template_update(ViewTemplateMessage::Typed(Field::Scale, "".into()));
        app.view_template_update(ViewTemplateMessage::Phase(Phase::Technical));
        assert_eq!((of(&app, &key).name(bim_library::Lang::En), of(&app, &key).scale, of(&app, &key).phase), ("Plan of the office", 50, Phase::Technical));
        assert_eq!((scale_of("20"), scale_of("1: 5"), scale_of("0"), scale_of("x")), (Some(20), Some(5), None, None));
        // what no rule takes: its detail and its hatching, seen in the sample wall at once
        app.view_template_update(ViewTemplateMessage::Detail(None, Some(Detail::Layers)));
        app.view_template_update(ViewTemplateMessage::Set(Flag::Hatched, false));
        assert_eq!((wall(&app, &key), of(&app, &key).level()), ("layers · not hatched".to_string(), bim_library::detail::Detail::D350));
        app.view_template_update(ViewTemplateMessage::Detail(None, Some(Detail::Outline)));
        assert_eq!(of(&app, &key).level(), bim_library::detail::Detail::D200);
        // dimensions, levels and the drawing set; a set the project lacks is not named
        app.view_template_update(ViewTemplateMessage::Set(Flag::Dimensions, false));
        app.view_template_update(ViewTemplateMessage::DrawingSet(Some("architectural-plan-50".into())));
        app.view_template_update(ViewTemplateMessage::DrawingSet(Some("no-such-set".into())));
        assert_eq!((of(&app, &key).dimensions, of(&app, &key).levels, of(&app, &key).drawing_set.as_deref()), (false, true, Some("architectural-plan-50")));
        // a rule: hidden, faint, its detail, its place, taken away
        let rules = |app: &App| of(app, &key).rules.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
        assert_eq!(rules(&app), ["furnishing", "services", "grids", "openings", "parts"]);
        app.view_template_update(ViewTemplateMessage::Set(Flag::Shown("furnishing".into()), false));
        app.view_template_update(ViewTemplateMessage::Set(Flag::Faint("grids".into()), true));
        app.view_template_update(ViewTemplateMessage::Detail(Some("openings".into()), Some(Detail::Outline)));
        app.view_template_update(ViewTemplateMessage::Move("parts".into(), true));
        app.view_template_update(ViewTemplateMessage::RuleRemove("services".into()));
        assert_eq!(rules(&app), ["furnishing", "grids", "parts", "openings"]);
        let t = of(&app, &key);
        assert_eq!((t.rules[0].look.hidden, t.rules[1].look.faint, t.rules[3].look.detail), (true, true, Some(Detail::Outline)));
        assert!(t.check().is_ok());
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), app.view_template_pane(p, l, &app.library));
            assert!(pane.find("Sample building, as this template draws it").is_ok() && pane.find("Remove the drawing template").is_ok() && pane.find("hatched where cut").is_ok() && pane.find("Copy to the project").is_err());
        }
        // a template of another library is not changed there, and is taken as a copy
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        let general = suite_library::general();
        app.view_template_update(ViewTemplateMessage::Pick("section-do-100".into()));
        app.view_template_update(ViewTemplateMessage::Set(Flag::Dimensions, false));
        assert_eq!(app.library.view_template("section-do-100"), general.view_template("section-do-100"));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2000.0), app.view_template_pane(p, l, general));
            assert!(pane.find("Copy to the project").is_ok() && pane.find("Remove the drawing template").is_err());
        }
        app.view_template_update(ViewTemplateMessage::Copy("section-do-100".into()));
        assert_eq!((app.libraries.source, app.view_template_view.picked.as_deref(), app.library.view_templates.len()), (Source::Project, Some("section-do-100-2"), 46));
        app.view_template_update(ViewTemplateMessage::Remove);
        assert_eq!((app.library.view_templates.len(), app.view_template_view.picked.clone()), (45, None));
    }

    #[test]
    fn a_rule_is_added_to_a_template_of_the_project_and_its_classes_typed() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "floor-plan-do-100".to_string();
        app.view_template_update(ViewTemplateMessage::Pick(key.clone()));
        let of = |app: &App| app.library.view_template(&key).cloned().unwrap();
        app.view_template_update(ViewTemplateMessage::RuleAdd);
        assert_eq!((of(&app).rules.len(), of(&app).rules[5].key.as_str()), (6, "rule-1"));
        // its classes, typed between commas: what is typed stays in the field
        app.view_template_update(ViewTemplateMessage::Classes("rule-1".into(), "IfcStair, IfcRailing, ".into()));
        assert_eq!((of(&app).rules[5].filter.classes.clone(), app.view_template_view.classes.clone()), (vec!["IfcStair".to_string(), "IfcRailing".to_string()], Some(("rule-1".to_string(), "IfcStair, IfcRailing, ".to_string()))));
        app.view_template_update(ViewTemplateMessage::Set(Flag::Faint("rule-1".into()), true));
        let stair = of(&app).look(&Described { class: "IfcStair".into(), ..Described::default() });
        let wall = of(&app).look(&Described { class: "IfcWall".into(), ..Described::default() });
        assert!(stair.faint && !wall.faint && of(&app).check().is_ok());
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.view_template_pane(app.theme.palette(), l, &app.library));
        assert!(pane.find("+ Rule").is_ok() && pane.find("6. new rule").is_ok());
    }

    #[test]
    fn a_rule_has_pens_for_what_is_cut_and_what_is_seen_and_a_colour() {
        use suite_library::{LibrariesMessage, Source};
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let key = "floor-plan-do-100".to_string();
        app.view_template_update(ViewTemplateMessage::Pick(key.clone()));
        let of = |app: &App| app.library.view_template(&key).cloned().unwrap();
        let (heavy, light) = (app.standard.pens[0].key.clone(), app.standard.pens[1].key.clone());
        let look = |app: &App| of(app).rules[3].look.clone();
        let rule = of(&app).rules[3].key.clone();
        // a pen of the drawing standard for what is cut, one for what is seen
        app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Cut, Some(heavy.clone())));
        app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Beyond, Some(light.clone())));
        assert_eq!((look(&app).cut, look(&app).beyond), (Some(heavy.clone()), Some(light)));
        // a pen the standard does not have is not taken; none gives the choice back to the kind of drawing
        app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Cut, Some("no-such-pen".into())));
        assert_eq!(look(&app).cut, Some(heavy));
        app.view_template_update(ViewTemplateMessage::Pen(rule.clone(), PenSlot::Cut, None));
        assert_eq!(look(&app).cut, None);
        // a colour typed as six hexadecimal digits: taken once it is one, and kept as typed until then; empty takes it away
        // what it takes: elements with a property
        let asked = |app: &App| of(app).rules[3].filter.property.clone();
        for (typed, property) in [("Diameter = 16", Some(("Diameter", "16"))), ("Diameter", Some(("Diameter", ""))), (" ", None)] {
            app.view_template_update(ViewTemplateMessage::Property(rule.clone(), typed.into()));
            assert_eq!(asked(&app), property.map(|(k, v)| (k.to_string(), v.to_string())));
        }
        app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "#b9".into()));
        assert_eq!((look(&app).colour, app.view_template_view.colour.clone()), (None, Some((rule.clone(), "#b9".to_string()))));
        app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "#b9b9b9".into()));
        assert_eq!(look(&app).colour, Some([0xb9, 0xb9, 0xb9]));
        app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "".into()));
        assert_eq!(look(&app).colour, None);
        app.view_template_update(ViewTemplateMessage::Colour(rule.clone(), "#336699".into()));
        // what the template draws follows, and the pane says so
        let class = of(&app).rules[3].filter.classes[0].clone();
        let drawn = of(&app).look(&Described { class, ..Described::default() });
        assert_eq!(drawn.colour, Some([0x33, 0x66, 0x99]));
        assert!(of(&app).check().is_ok());
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 3000.0), app.view_template_pane(app.theme.palette(), Language::English, &app.library));
        assert!(pane.find("Pen when cut").is_ok() && pane.find("Pen when seen").is_ok() && pane.find("Colour").is_ok());
    }
}

pub mod library {
    #![allow(dead_code)]
    use suite_library::*;
    use suite_library::buildups::BuildUpMessage;
    use suite_library::standards::{Setting};
    use suite_library::systems::SystemMessage;
    use crate::app::{App, Message};
    use bim_library::hatch::{self};
    use bim_library::{HatchSet, Library, LinearRole, Role, SystemGroup};
    use openaec_ui::Language;


    fn categories(tree: &[(Heading, Vec<(Category, usize)>)], heading: Heading) -> Vec<Category> {
        tree.iter().find(|(h, _)| *h == heading).map_or(Vec::new(), |(_, list)| list.iter().map(|(category, _)| *category).collect())
    }

    #[test]
    fn each_source_lists_what_it_holds_by_the_kind_of_thing() {
        let mut app = App::default();
        // the general library: materials, the planar elements together, the linear ones with the
        // steel table, the systems, and the hatches: the suite's own, and those of its standard
        let general = app.library_tree();
        assert_eq!(general.iter().map(|(heading, _)| *heading).collect::<Vec<_>>(), [Heading::Materials, Heading::Planar, Heading::Linear, Heading::Systems, Heading::Objects, Heading::Connections, Heading::Services, Heading::Lod, Heading::Codes, Heading::Sets, Heading::Hatches]);
        assert_eq!(general.iter().find(|(heading, _)| *heading == Heading::Codes).map(|(_, list)| list.clone()), Some(vec![(Category::Codes, Library::starter().codes.len())]));
        assert_eq!(categories(&general, Heading::Planar), Role::ALL.map(Category::Planar));
        assert_eq!(general[0].1, [(Category::Materials, Library::starter().materials.len())]);
        assert!(categories(&general, Heading::Linear).starts_with(&[Category::Linear(LinearRole::Column), Category::Linear(LinearRole::Beam)]));
        assert_eq!(categories(&general, Heading::Linear).last(), Some(&Category::Steel));
        assert_eq!(categories(&general, Heading::Systems).len(), SystemGroup::ALL.len());
        assert_eq!(categories(&general, Heading::Hatches), [Category::HatchSet(HatchSet::OpenAec), Category::Hatches]);
        // the first category shows until another is picked
        assert_eq!(app.category(), Category::Materials);
        // a country: its hatches; the Netherlands its drawing standard first, and the types of
        // its template that it has
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
        assert_eq!((app.libraries.source, app.libraries.country), (Source::Country, Country::Germany));
        let germany = app.library_tree();
        assert_eq!((categories(&germany, Heading::Hatches), categories(&germany, Heading::Linear)), (vec![Category::Hatches], vec![Category::Steel]));
        assert_eq!((app.category(), app.shown_hatches(bim_library::Lang::En).1), (Category::Hatches, "DIN 1356"));
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
        let netherlands = app.library_tree();
        assert_eq!(categories(&netherlands, Heading::Standard), [Category::Kinds, Category::Scales, Category::LinePatterns, Category::Pens, Category::LineStyles, Category::TextStyles]);
        assert_eq!(categories(&netherlands, Heading::Hatches), [Category::HatchSet(HatchSet::Nen47), Category::HatchSet(HatchSet::OpenAec), Category::Hatches]);
        assert!(netherlands.iter().all(|(_, list)| list.iter().all(|(category, count)| *count > 0 || category.of_standard())), "only what the template has: {netherlands:?}");
        assert!(categories(&netherlands, Heading::Planar).contains(&Category::Planar(Role::Wall)) && categories(&netherlands, Heading::Systems).is_empty());
        assert_eq!((app.category(), app.shown_hatches(bim_library::Lang::En).1), (Category::Kinds, "NEN 47"));
        // a company: its house style; the project: its own library and its standard
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Company));
        assert_eq!(app.library_tree(), [(Heading::House, vec![(Category::Colours, 6), (Category::Fonts, 2), (Category::Sheets, 5)])]);
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        app.library.materials.truncate(2);
        let project = app.library_tree();
        assert_eq!(project[0].1, [(Category::Materials, 2)]);
        assert_eq!(categories(&project, Heading::Standard).first(), Some(&Category::Kinds));
        assert_eq!(categories(&project, Heading::Hatches), [Category::HatchSet(HatchSet::Nen47), Category::HatchSet(HatchSet::OpenAec), Category::Hatches]);
    }

    #[test]
    fn the_projects_hatches_are_those_of_the_standard_it_chose() {
        use bim_library::HatchKind;
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let shown = |app: &App| (app.shown_hatches(bim_library::Lang::En).1.to_string(), app.chosen_hatch(HatchKind::Brick).map(|h| h.set));
        // the signs on a colour a project starts with, then the black ones
        assert_eq!(shown(&app), ("NEN 47 in colour".to_string(), Some(HatchSet::OpenAec)));
        assert!(app.library.choose_hatch_standard("nen47"));
        assert_eq!(shown(&app), ("NEN 47".to_string(), Some(HatchSet::Nen47)));
        // another source keeps the standard it has
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
        assert_eq!(shown(&app), ("DIN 1356".to_string(), None));
    }

    #[test]
    fn a_category_shows_its_tiles_and_a_click_edits_or_looks() {
        let mut app = App::default();
        let l = Language::English;
        let click = |app: &mut App, pane: bool, label: &str| {
            let messages: Vec<Message> = {
                let palette = app.theme.palette();
                let part = if pane { app.libraries_pane(palette, l) } else { app.libraries_page(palette, l) };
                let mut ui = crate::app::test_ui_of(iced::Size::new(if pane { 260.0 } else { 1200.0 }, 2600.0), part);
                ui.click(label).unwrap_or_else(|_| panic!("no {label}"));
                ui.into_messages().collect()
            };
            for message in messages {
                let _ = app.update(message);
            }
        };
        // the project: the tree's walls, their tiles, and a click on one opens its editor
        click(&mut app, true, "Project");
        click(&mut app, true, "Walls");
        assert_eq!((app.libraries.source, app.category(), app.buildup_view.shown()), (Source::Project, Category::Planar(Role::Wall), Role::Wall));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 1400.0), app.libraries_page(app.theme.palette(), l));
            assert!(page.find("Walls").is_ok() && page.find("+ Build-up").is_ok() && page.find("Concrete 200").is_ok() && page.find("200 mm · layers: 1").is_ok());
        }
        click(&mut app, false, "Concrete 200");
        let wall = app.buildup_view.picked.clone().expect("the wall is picked to edit");
        assert_eq!(app.library.name(&wall, bim_library::Lang::En).as_deref(), Some("Concrete 200"));
        // another category lets go of it; the last tile makes one more of that category
        click(&mut app, true, "Floors");
        assert_eq!((app.buildup_view.picked.clone(), app.category()), (None, Category::Planar(Role::Floor)));
        let floors = app.library.buildups_of(Role::Floor).count();
        click(&mut app, false, "+ Build-up");
        assert_eq!(app.library.buildups_of(Role::Floor).count(), floors + 1);
        // the general library: a click looks at a tile, and the pane makes a copy to edit
        click(&mut app, true, "General");
        click(&mut app, true, "Timber frames");
        click(&mut app, false, "Timber frame 38×140 c/c 600");
        assert_eq!(app.libraries.looked, Some(Item::System(Shelf::General, "system.timber-frame-140".into())));
        {
            let mut side = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.library_side(app.theme.palette(), l));
            assert!(side.find("Edit a copy in the project").is_ok() && side.find("IfcWallType STANDARD").is_ok());
            side.click("Edit a copy in the project").unwrap();
            let messages: Vec<Message> = side.into_messages().collect();
            for message in messages {
                let _ = app.update(message);
            }
        }
        assert_eq!((app.libraries.source, app.category(), app.system_view.picked.as_deref()), (Source::Project, Category::Systems(SystemGroup::TimberFrame), Some("own.timber-frame.1")));
        // the drawing standard: a tile is picked to set, and the last one makes a kind
        click(&mut app, true, "Kinds of drawing");
        click(&mut app, false, "pile plan");
        assert_eq!((app.standard_view.picked.clone(), app.system_view.picked.clone()), (Some(Setting::Kind("pile-plan".into())), None));
        let kinds = app.standard.kinds.len();
        click(&mut app, false, "+ Kind of drawing");
        assert_eq!(app.standard.kinds.len(), kinds + 1);
        click(&mut app, true, "Line weights");
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(app.theme.palette(), l));
            assert!(page.find("0.35 mm").is_ok() && page.find("+ Line weight").is_ok());
        }
    }

    #[test]
    fn a_material_tile_names_its_kind_of_material_not_its_key() {
        let general = Library::starter();
        let cladding = general.material("timber-cladding").expect("the cladding");
        let kind = general.material("timber").expect("the timber");
        assert_eq!(cladding.hatch, bim_library::HatchKind::Timber);
        for (language, lang) in [(Language::Dutch, bim_library::Lang::Nl), (Language::English, bim_library::Lang::En)] {
            let app = App::default();
            let mut page = crate::app::test_ui_of(iced::Size::new(1400.0, 12000.0), app.libraries_page(app.theme.palette(), language));
            assert!(page.find(cladding.name(lang)).is_ok(), "the tile of the cladding");
            assert!(page.find("timber-cladding").is_err(), "the key of a material is no text for the tile");
            assert!(page.find(kind.name(lang)).is_ok(), "the kind of material, in the language of the window");
        }
    }

    #[test]
    fn the_ifcx_tab_shows_the_node_of_every_thing_of_the_category() {
        let mut app = App::default();
        let l = Language::English;
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        // every material of the project, as its file keeps it
        let materials = app.category_code(l, Category::Materials);
        assert_eq!(materials.len(), app.library.materials.len());
        let (name, _, on, node) = materials.iter().find(|(name, ..)| name == "brickwork").expect("the brick");
        assert_eq!((name.as_str(), *on), ("brickwork", false));
        assert_eq!((node["path"].as_str(), node["attributes"]["openaec::material"]["key"].as_str()), (Some(bim_library::ifcx::material_path("brick").as_str()), Some("brick")));
        // the tab is picked on the page and stays while the category changes; a click on a
        // node's name picks the thing, as its tile does
        let _ = app.libraries_update(LibrariesMessage::Page(Page::Code));
        let _ = app.libraries_update(LibrariesMessage::Category(Category::Systems(SystemGroup::TimberFrame)));
        assert_eq!(app.libraries.page, Page::Code);
        let messages: Vec<Message> = {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 6000.0), app.libraries_page(app.theme.palette(), l));
            assert!(page.find("IFCX").is_ok() && page.find("Tiles").is_ok() && page.find("Copy").is_ok() && page.find("+ System").is_err());
            page.click("Timber frame 38×140 c/c 600").expect("the frame's node");
            page.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!((app.system_view.picked.as_deref(), app.libraries.page), (Some("system.timber-frame-140"), Page::Code));
        let frames = app.category_code(l, Category::Systems(SystemGroup::TimberFrame));
        assert_eq!(frames.iter().filter(|(_, _, on, _)| *on).count(), 1);
        assert!(frames[0].3["attributes"].get("openaec::systemtype").is_some(), "{}", frames[0].3);
        // the drawing standard: a node per kind of drawing, and the scales in the standard's own
        let kinds = app.category_code(l, Category::Kinds);
        assert_eq!(kinds.len(), app.standard.kinds.len());
        assert_eq!(kinds[1].3["attributes"]["openaec::drawing::kind"]["key"], "floor-plan");
        let scales = app.category_code(l, Category::Scales);
        assert_eq!((scales.len(), scales[0].3["attributes"]["openaec::drawing::standard"]["scales"][0].as_u64()), (1, Some(1)));
        // what is no node of a file says so
        assert!(app.category_code(l, Category::Steel).is_empty() && app.category_code(l, Category::Hatches).is_empty());
        // another library's node looks at its thing
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        let general = app.category_code(l, Category::Planar(Role::Wall));
        assert!(matches!(general[0].1, Some(Message::Libraries(LibrariesMessage::Look(Item::BuildUp(Shelf::General, _))))));
    }

    #[test]
    fn an_item_shows_its_costs_and_its_other_aspects_with_their_source() {
        use bim_library::aspect::{Aspect, Kind, Origin};
        use bim_library::cost::{Cost, Index, Unit};
        let mut app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        let wall = app.library.buildups[0].id.clone();
        let path = bim_library::ifcx::buildup_path(&wall);
        let origin = Origin { source: "an offer".into(), date: "2026-03-12".into(), region: Some("NL".into()) };
        let cost = Cost { unit: Unit::SquareMetre, currency: "EUR".into(), material: 48.0, labour: 31.5, index: Some(Index { name: "BDB".into(), value: 120.0 }), ..Cost::default() };
        app.library.set_cost(&path, &cost, origin.clone()).unwrap();
        app.library.set_aspect(Aspect { item: path, kind: Kind::Maker, origin, properties: [("gtin".to_string(), serde_json::json!("8712345678906"))].into() }).unwrap();
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, l, &Item::BuildUp(Shelf::Project, wall)));
        assert!(pane.find("Costs").is_ok() && pane.find("79.50 EUR/m²").is_ok() && pane.find("material 48.00 · labour 31.50").is_ok() && pane.find("BDB 120").is_ok());
        assert!(pane.find("Not verified: a reference price.").is_ok() && pane.find("Maker").is_ok() && pane.find("gtin: 8712345678906").is_ok());
        // an item without aspects shows none
        let key = app.library.materials[0].key.clone();
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, l, &Item::Material(Shelf::Project, key)));
        assert!(pane.find("Costs").is_err());
    }

    #[test]
    fn a_build_up_and_a_material_show_their_levels_of_detail() {
        let app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        // a layered build-up of the general library: the three levels side by side
        let layered = general().buildups.iter().find(|b| b.layers.len() >= 3).expect("a layered build-up");
        let id = layered.id.clone();
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.look_pane(palette, l, &Item::BuildUp(Shelf::General, id)));
            assert!(pane.find("Levels of detail").is_ok() && pane.find("LOD 200").is_ok() && pane.find("LOD 350").is_ok() && pane.find("LOD 500").is_ok());
            // at 200 only the names of its materials are filled in
            let materials = layered.layers.iter().map(|layer| layer.material.as_str()).collect::<std::collections::BTreeSet<_>>().len();
            assert!(pane.find(format!("{materials} data")).is_ok());
        }
        // a graded material: what is known of it, and from which level
        let (shelf, graded) = [Shelf::General, Shelf::Netherlands].into_iter().find_map(|shelf| app.shelf(shelf).materials.iter().find(|m| m.class().is_some()).map(|m| (shelf, m))).expect("a material with a strength class");
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.look_pane(palette, l, &Item::Material(shelf, graded.key.clone())));
        assert!(pane.find("Data per level of detail").is_ok() && pane.find("Strength class").is_ok() && pane.find("Source").is_ok() && pane.find("Grade").is_ok());
    }

    #[test]
    fn a_linear_type_and_a_system_type_show_their_levels_of_detail() {
        let app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        // a linear type: the three levels side by side, and its data with the level of each
        let beam = general().linear_types.first().expect("a linear type");
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, l, &Item::Linear(Shelf::General, beam.id.clone())));
            assert!(pane.find("Levels of detail").is_ok() && pane.find("LOD 200").is_ok() && pane.find("LOD 350").is_ok() && pane.find("LOD 500").is_ok());
            assert!(pane.find("3 data").is_ok() && pane.find("Data per level of detail").is_ok());
            for known in ["Kind", "Size", "Material", "Profile", "Key"] {
                assert!(pane.find(known).is_ok(), "{known}");
            }
            assert!(pane.find(beam.id.as_str()).is_ok());
        }
        // a system type with layers: the same, as a cut across its face
        let layered = general().system_types.iter().find(|t| t.layers.len() >= 3).expect("a system with layers");
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.look_pane(palette, l, &Item::System(Shelf::General, layered.id.clone())));
            assert!(pane.find("Levels of detail").is_ok() && pane.find("LOD 200").is_ok() && pane.find("LOD 500").is_ok() && pane.find("3 data").is_ok() && pane.find("7 data").is_ok());
            for known in ["Group", "Depth", "Panels", "Layers", "Key"] {
                assert!(pane.find(known).is_ok(), "{known}");
            }
        }
        // in Dutch the data are named in Dutch
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.look_pane(palette, Language::Dutch, &Item::Linear(Shelf::General, beam.id.clone())));
        assert!(pane.find("Detailniveaus").is_ok() && pane.find("3 gegevens").is_ok() && pane.find("Maat").is_ok() && pane.find("Sleutel").is_ok());
    }

    #[test]
    fn a_build_up_shows_its_price_and_its_resistance_from_its_materials() {
        use bim_library::aspect::Origin;
        use bim_library::cost::{Cost, Unit};
        use bim_library::physics::Physics;
        let mut app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        let wall = app.library.buildups[0].clone();
        let origin = Origin { source: "an offer".into(), date: "2026-03-12".into(), region: None };
        let item = Item::BuildUp(Shelf::Project, wall.id.clone());
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.look_pane(palette, l, &item));
            assert!(pane.find("the layers alone").is_err());
        }
        for layer in &wall.layers {
            let path = bim_library::ifcx::material_path(&layer.material);
            app.library.set_cost(&path, &Cost { unit: Unit::CubicMetre, currency: "EUR".into(), material: 200.0, labour: 100.0, ..Cost::default() }, origin.clone()).unwrap();
            app.library.set_physics(&layer.material, &Physics { conductivity: Some(1.0), ..Physics::default() }, origin.clone()).unwrap();
        }
        let price = wall.thickness() * 300.0;
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1400.0), app.look_pane(palette, l, &item));
        assert!(pane.find(format!("{price:.2} EUR/m² (from its materials, a reference price)")).is_ok());
        assert!(pane.find(format!("R {:.2} m²K/W (the layers alone)", wall.thickness())).is_ok());
    }

    #[test]
    fn the_2d_components_of_ocondat_show_by_series_in_the_dutch_library() {
        let mut app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        let of = |app: &App| app.library_tree().into_iter().find(|(heading, _)| *heading == Heading::Components).map(|(_, categories)| categories);
        assert_eq!(of(&app), None, "not among the project's own");
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Country));
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
        let series = of(&app).expect("the Dutch library has the components");
        assert_eq!((series.len(), series.iter().map(|(_, count)| count).sum::<usize>()), (25, 1307));
        assert_eq!(series[0].0.label(l), "Basic Materials");
        // a search finds one from anywhere, and looking at it shows its series
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        assert_eq!(of(&app), None);
        let anchor = Item::Component("gen-betonanker-m10".into());
        assert!(app.library_search("betonanker-m10", l).iter().any(|f| f.item == anchor && f.place == "Project Ocondat"));
        let _ = app.libraries_update(LibrariesMessage::Look(anchor.clone()));
        assert_eq!((app.libraries.source, app.libraries.country, app.category().label(l), app.libraries.looked.clone()), (Source::Country, Country::Netherlands, "Basic Materials", Some(anchor.clone())));
        // its tiles, and its node with its layer, its source and its licence
        assert_eq!(app.category_tiles(palette, l, app.category()).len(), 162);
        let code = app.category_code(l, app.category());
        let (_, press, looked, node) = code.iter().find(|(name, ..)| name == "Betonanker-m10").expect("the anchor's node");
        assert!(*looked && matches!(press, Some(Message::Libraries(LibrariesMessage::Look(Item::Component(id)))) if id == "gen-betonanker-m10"));
        let own = &node["attributes"]["openaec::component"];
        assert_eq!((own["layer"].as_str(), own["licence"].as_str(), own["maker"].as_str()), (Some("S-DETL-00"), Some("LGPL-3.0"), Some("generic")));
        // the pane says how it is categorised and where it is from
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 700.0), app.look_pane(palette, l, &anchor));
        assert!(pane.find("S-DETL-00").is_ok() && pane.find("LGPL-3.0").is_ok() && pane.find("IfcMechanicalFastener · USERDEFINED").is_ok() && pane.find("145 × 10 mm").is_ok());
    }

    #[test]
    fn the_hatches_of_nen_47_and_the_suites_own_show_as_tiles_and_as_code() {
        let mut app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        // the Netherlands: both sets, and what each kind of material is drawn with
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Netherlands));
        let hatches = app.library_tree().into_iter().find(|(heading, _)| *heading == Heading::Hatches).map(|(_, list)| list);
        assert_eq!(hatches, Some(vec![(Category::HatchSet(HatchSet::Nen47), 27), (Category::HatchSet(HatchSet::OpenAec), 76), (Category::Hatches, 9)]));
        // a tile per sign of NEN 47; a click looks at it in the right pane
        let _ = app.libraries_update(LibrariesMessage::Category(Category::HatchSet(HatchSet::Nen47)));
        let messages: Vec<Message> = {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 3000.0), app.libraries_page(palette, l));
            assert!(page.find("NEN 47").is_ok() && page.find("Country · Netherlands · 27").is_ok() && page.find("brickwork").is_ok() && page.find("NEN 47 · 12").is_ok());
            page.click("softwood").expect("the tile of sign 12");
            page.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!((app.libraries.looked.clone(), app.category()), (Some(Item::Hatch("nen47-12".into())), Category::HatchSet(HatchSet::Nen47)));
        {
            let mut side = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.library_side(palette, l));
            assert!(side.find("softwood").is_ok() && side.find("12 · softwood").is_ok() && side.find("1.5 × 1.5 mm").is_ok() && side.find("45°").is_ok() && side.find("0.75").is_ok() && side.find("none: the paper").is_ok() && side.find("nen47-12").is_ok());
            assert!(side.find("Edit a copy in the project").is_err(), "a hatch has no copy to edit yet");
        }
        // the suite's own: the sign on a colour, and under it one kind of material each
        let _ = app.libraries_update(LibrariesMessage::Category(Category::HatchSet(HatchSet::OpenAec)));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 4000.0), app.libraries_page(palette, l));
            assert!(page.find("OpenAEC").is_ok() && page.find("OpenAEC · 12").is_ok() && page.find("spruce").is_ok() && page.find("OpenAEC · 12 · softwood").is_ok() && page.find("phenolic foam").is_ok());
        }
        let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("openaec-12-spruce".into())));
        let fill = hatch::hatch("openaec-12-spruce").and_then(|h| h.fill).expect("spruce has a colour");
        {
            let mut side = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.library_side(palette, l));
            assert!(side.find("spruce").is_ok() && side.find("12 · softwood").is_ok() && side.find(suite_library::materials::hex(fill).as_str()).is_ok());
        }
        // as code: a node per hatch, the one looked at marked, and first on the page
        let _ = app.libraries_update(LibrariesMessage::Page(Page::Code));
        let code = app.category_code(l, Category::HatchSet(HatchSet::OpenAec));
        assert_eq!((code.len(), code.iter().filter(|(_, _, on, _)| *on).count()), (76, 1));
        let (name, press, _, node) = code.iter().find(|(_, _, on, _)| *on).expect("the one looked at");
        assert_eq!((name.as_str(), node["path"].as_str(), node["attributes"]["openaec::hatch"]["key"].as_str()), ("spruce", Some(hatch::hatch_path("openaec-12-spruce").as_str()), Some("openaec-12-spruce")));
        assert!(matches!(press, Some(Message::Libraries(LibrariesMessage::Look(Item::Hatch(key)))) if key == "openaec-12-spruce"));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 20000.0), app.libraries_page(palette, l));
            assert!(page.find("spruce").is_ok() && page.find("Copy").is_ok());
        }
        // found by its own name, by its key, and by the name of its sign
        let found = |query: &str| -> Vec<String> { app.library_search(query, l).into_iter().filter_map(|f| if let Item::Hatch(key) = f.item { Some(key) } else { None }).collect() };
        assert_eq!(found("spruce"), ["openaec-12-spruce", "openaec-12-spruce-clt", "openaec-12-spruce-treated"]);
        assert_eq!(found("peat"), ["openaec-25-peat"]);
        assert_eq!(found("unreinforced"), ["nen47-7", "openaec-7"], "each set has its own of a sign");
        assert!(found("softwood").len() > 18, "the kinds under a sign are found by the sign's name");
        // looked at from a source that lacks its set, it shows in the Netherlands'; the general
        // library has the suite's own
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("nen47-1".into())));
        assert_eq!((app.libraries.source, app.libraries.country, app.category(), app.libraries.looked.clone()), (Source::Country, Country::Netherlands, Category::HatchSet(HatchSet::Nen47), Some(Item::Hatch("nen47-1".into()))));
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("openaec-1".into())));
        assert_eq!((app.libraries.source, app.category()), (Source::General, Category::HatchSet(HatchSet::OpenAec)));
        // another country has only what its standard draws each kind of material with
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
        assert_eq!(app.library_tree().into_iter().find(|(heading, _)| *heading == Heading::Hatches).map(|(_, list)| list), Some(vec![(Category::Hatches, 9)]));
    }

    #[test]
    fn the_3d_tab_shows_the_picked_thing_and_pulls_its_layers_apart() {
        let mut app = App::default();
        let l = Language::English;
        let palette = app.theme.palette();
        let _ = app.libraries_update(LibrariesMessage::Source(Source::Project));
        let _ = app.libraries_update(LibrariesMessage::Page(Page::Solid));
        // nothing picked: the tab says what to pick
        assert!(app.library_scene(l).is_none());
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(palette, l));
            assert!(page.find("3D").is_ok() && page.find("Pick a build-up, a linear type, a steel profile or a system under Tiles: it stands here in 3D.").is_ok());
        }
        // a timber frame picked: its parts stand there, in layers, and the tab stays
        let _ = app.update(Message::SystemType(SystemMessage::Pick("system.timber-frame-140".into())));
        assert_eq!((app.libraries.page, app.libraries.apart), (Page::Solid, false));
        let (name, scene) = app.library_scene(l).expect("the frame in 3D");
        assert!(name == "Timber frame 38×140 c/c 600" && scene.bodies.len() > 8 && scene.layers() > 1, "{name}: {} solids in {} layers", scene.bodies.len(), scene.layers());
        let messages: Vec<Message> = {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(palette, l));
            assert!(page.find("Timber frame 38×140 c/c 600").is_ok() && page.find("Drag to turn it.").is_ok() && page.find("+ System").is_err());
            page.click("Pulled apart").expect("the way to pull it apart");
            page.into_messages().collect()
        };
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.libraries.apart);
        // what is changed in the editor shows: studs closer to one another are more solids
        let frame = app.library.system_types.iter_mut().find(|t| t.id == "system.timber-frame-140").expect("the frame");
        frame.grid.bay = 0.3;
        assert!(app.library_scene(l).expect("the frame").1.bodies.len() > scene.bodies.len());
        // a wall of the project: a slab per layer
        let wall = app.library.buildups_of(Role::Wall).find(|b| b.layers.len() >= 3).map(|b| (b.id.clone(), b.layers.len())).expect("a layered wall");
        let _ = app.update(Message::BuildUp(BuildUpMessage::Pick(wall.0)));
        let layers = app.library_scene(l).expect("the wall").1.layers();
        assert!(layers >= 2 && layers <= wall.1, "{layers} of {}", wall.1);
        // another library: what is looked at; a profile is one solid, with nothing to pull apart
        let _ = app.libraries_update(LibrariesMessage::Source(Source::General));
        assert!(app.library_scene(l).is_none());
        let _ = app.libraries_update(LibrariesMessage::Look(Item::Steel("HEA 200".into())));
        assert_eq!(app.library_scene(l).map(|(name, scene)| (name, scene.bodies.len(), scene.layers())), Some(("HEA 200".to_string(), 1, 1)));
        {
            let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 900.0), app.libraries_page(palette, l));
            assert!(page.find("HEA 200").is_ok() && page.find("Pulled apart").is_err());
        }
        // a hatch has no view in 3D
        let _ = app.libraries_update(LibrariesMessage::Look(Item::Hatch("openaec-1".into())));
        assert!(app.library_scene(l).is_none());
    }

    #[test]
    fn a_search_finds_types_profiles_and_kinds_of_drawing_and_shows_them_where_they_live() {

        let mut app = App::default();
        let l = Language::English;
        assert!(app.library_search("b", l).is_empty(), "from two letters on");
        // a material, a build-up and a steel profile, each once though two libraries hold them
        let found = app.library_search("concrete", l);
        assert_eq!(found.iter().filter(|f| f.kind == "Materials" && f.name == "concrete").count(), 1);
        assert!(found.iter().any(|f| matches!(f.item, Item::BuildUp(Shelf::Project, _))), "{found:?}");
        let steel = app.library_search("HEA 200", l);
        assert_eq!(steel.first().map(|f| (f.kind, f.item.clone())), Some(("Steel profiles", Item::Steel("HEA 200".into()))));
        // the Dutch template's types by the names the template gives them
        let beam = app.library_search("BK 300", l).into_iter().find(|f| f.kind == "Linear types").expect("a beam of the template");
        assert!(matches!(beam.item, Item::Linear(Shelf::Netherlands, _)));
        // looking at it shows it on the page of its country, in its category, with it picked
        let _ = app.libraries_update(LibrariesMessage::Search("BK 300".into()));
        let _ = app.libraries_update(LibrariesMessage::Look(beam.item.clone()));
        assert_eq!((app.libraries.source, app.libraries.country, app.libraries.query.as_str(), app.libraries.looked.clone()), (Source::Country, Country::Netherlands, "", Some(beam.item)));
        assert!(matches!(app.category(), Category::Linear(_)));
        // a kind of drawing by its name or its code; opening it shows it in its standard
        let plans = app.library_search("pile", l);
        let Some(Item::Setting(setting)) = plans.iter().find(|f| f.kind == "Kinds of drawing").map(|f| f.item.clone()) else { panic!("{plans:?}") };
        let _ = app.libraries_update(LibrariesMessage::Search("pile".into()));
        let _ = app.libraries_update(LibrariesMessage::Open(setting.clone()));
        assert_eq!((app.libraries.source, app.libraries.country, app.libraries.query.as_str(), app.category()), (Source::Country, Country::Netherlands, "", Category::Kinds));
        assert_eq!(app.standard_view.picked, Some(setting));
        // the page shows what was found, with a look at each
        let _ = app.libraries_update(LibrariesMessage::Search("HEA 2".into()));
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 800.0), app.libraries_page(app.theme.palette(), l));
        let found = app.library_search("HEA 2", l).len();
        assert!(page.find("HEA 200").is_ok() && page.find("HEA 240").is_ok() && page.find(format!("Search results · {found}").as_str()).is_ok());
    }

    #[test]
    fn the_page_and_the_pane_show_the_source_picked() {
        let mut app = App::default();
        let _ = app.libraries_update(LibrariesMessage::Country(Country::Germany));
        {
            let mut pane = crate::app::test_ui_of(iced::Size::new(260.0, 600.0), app.libraries_pane(app.theme.palette(), Language::English));
            // the countries stand under the sources while Country shows, and the tree under them
            assert!(pane.find("Germany").is_ok() && pane.find("Company").is_ok() && pane.find("Hatches").is_ok() && pane.find("By kind of material").is_ok() && pane.find("Steel profiles").is_ok());
        }
        let mut page = crate::app::test_ui_of(iced::Size::new(1200.0, 800.0), app.libraries_page(app.theme.palette(), Language::English));
        assert!(page.find("By kind of material").is_ok() && page.find("Country · Germany · 9 · DIN 1356").is_ok());
        // a hatch is named after the general library's material of its kind
        assert!(page.find("brickwork").is_ok() && page.find("air cavity").is_ok());
    }
}

pub mod explorer_tab_modelled {
    #![allow(dead_code)]
    use suite_library::explorer_tab::*;
    use crate::app::ext::*;
    use crate::app::{App};
    use bim_core::element::PlanarForm;
    use bim_core::{Shape, SystemDef};
    use bim_library::{Role};
    use std::collections::HashSet;


    #[test]
    fn a_layered_wall_written_as_ifc4_reads_back_with_its_layers() {
        use bim_core::{PlanarDef, Shape};
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        let id = app.add_element("Wall", None, Shape::Planar(wall)).unwrap();
        app.select_modelled(id);
        assert_eq!(app.assign_build_up("wall.cavity-pir-360"), 1);
        let scene = app.model.clone().unwrap();
        let said = |model: &crate::model::Model, element: u64, key: &str| model.element_props(element).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let layers = said(&scene, id.0, "Layers").expect("the modelled wall says its layers");
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "wall.ifc").unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        // a wall, not a proxy, with one layer set of four layers, the cavity ventilated
        assert_eq!((text.matches("=IFCWALL(").count(), text.matches("=IFCBUILDINGELEMENTPROXY(").count()), (1, 0), "{text}");
        assert_eq!((text.matches("=IFCMATERIALLAYERSET(").count(), text.matches("=IFCMATERIALLAYER(").count()), (1, 4));
        assert!(text.contains(",.T.,'air cavity'") && text.contains(",.F.,'brickwork'"), "the cavity alone is ventilated");
        assert!(text.contains("IFCMATERIALLAYERSETUSAGE(") && text.contains(".AXIS2.,.POSITIVE.,-0.18"), "centred on the axis");
        assert!(text.contains("'Brickwork-air cavity-PIR insulation-sand-lime brick 360'"));
        // read back: the same layers, thicknesses and material names, and the type's name
        let source = crate::loaders::Source::Bytes { name: "wall.ifc".into(), data: std::sync::Arc::new(bytes) };
        let back = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        // one wall (its solids come by colour, each naming it)
        let mut read: Vec<u64> = back.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
        read.dedup();
        assert_eq!(read.len(), 1);
        assert_eq!(said(&back, read[0], "Layers"), Some(layers.clone()));
        assert_eq!(layers, "brickwork 100, air cavity 40, PIR insulation 100, sand-lime brick 120");
        assert_eq!(said(&back, read[0], "Type").as_deref(), Some("Brickwork-air cavity-PIR insulation-sand-lime brick 360"));
        assert_eq!(said(&back, read[0], "IfcType").as_deref(), Some("IfcWall"));
    }

    #[test]
    fn a_modelled_building_written_as_ifc4_has_its_openings_its_grid_and_extrusions() {
        use bim_core::{LinearDef, OpeningKind, PlanarDef, PointDef, ProfileDef, Shape};
        use glam::{DVec2, DVec3};
        let mut app = App::default();
        app.new_model("Level 0");
        let planar = |form, thickness| Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None });
        let wall = app.add_element("Wall", None, planar(PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(6.0, 0.0), base: 0.0, height: 3.0 }, 0.2)).unwrap();
        let point = |x: f64, z: f64, size: DVec3, kind| Shape::Point(PointDef { at: DVec3::new(x, 0.0, z), rotation: 0.0, size, opening: Some(kind), mirrored: false, role: Default::default() });
        let door = app.add_element("Door", None, point(1.5, 0.0, DVec3::new(0.9, 0.04, 2.1), OpeningKind::Door)).unwrap();
        let window = app.add_element("Window", None, point(4.5, 0.9, DVec3::new(1.2, 0.04, 1.2), OpeningKind::Window)).unwrap();
        // apart from the wall and each other, so no joint changes their ends
        let slab = vec![DVec2::new(20.0, 0.0), DVec2::new(25.0, 0.0), DVec2::new(25.0, 4.0), DVec2::new(20.0, 4.0)];
        app.add_element("Floor", None, planar(PlanarForm::Slab { outline: slab, holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, 0.25)).unwrap();
        let linear = |start: DVec3, end: DVec3| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
        app.add_element("Column", None, linear(DVec3::new(10.0, 5.0, 0.0), DVec3::new(10.0, 5.0, 3.0))).unwrap();
        app.add_element("Beam", None, linear(DVec3::new(12.0, 8.0, 3.0), DVec3::new(17.0, 8.0, 3.0))).unwrap();
        // two grid lines, one each way
        app.modeller.model.add_grid(DVec2::new(-1.0, -2.0), DVec2::new(-1.0, 10.0)).unwrap();
        app.modeller.model.add_grid(DVec2::new(-2.0, -1.0), DVec2::new(30.0, -1.0)).unwrap();
        app.show_modelled();
        let scene = app.model.clone().unwrap();
        let bytes = crate::export::to_bytes(&scene, &app.document_now(), "building.ifc").unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let count = |what: &str| text.matches(what).count();
        // the door and the window each fill an opening that voids the wall
        assert_eq!((count("=IFCOPENINGELEMENT("), count("=IFCRELVOIDSELEMENT("), count("=IFCRELFILLSELEMENT(")), (2, 2, 2), "{text}");
        // one of each: found by its class
        let entity = |class: &str| text.lines().find(|l| l.contains(&format!("={class}("))).and_then(|l| l.split('=').next()).map(str::to_string).unwrap_or_else(|| panic!("{class}"));
        let (wall_ref, door_ref, window_ref) = (entity("IFCWALL"), entity("IFCDOOR"), entity("IFCWINDOW"));
        assert_eq!(text.lines().filter(|l| l.contains("=IFCRELVOIDSELEMENT(") && l.contains(&format!(",{wall_ref},"))).count(), 2);
        for filler in [&door_ref, &window_ref] {
            assert!(text.lines().any(|l| l.contains("=IFCRELFILLSELEMENT(") && l.ends_with(&format!(",{filler});"))), "{filler} fills an opening");
        }
        // the grid: one axis each way
        assert_eq!((count("=IFCGRID("), count("=IFCGRIDAXIS(")), (1, 2));
        // wall, slab, column and beam extruded; the door and window, of frames and leaves, stay triangles
        assert_eq!(count("=IFCEXTRUDEDAREASOLID("), 4 + 2, "four bodies and two openings");
        assert!(count("'SweptSolid'") >= 6 && count("'Tessellation'") >= 2);
        let _ = (wall, door, window);
        // read back by the app's own reader: the walls, slab, column, beam, door and window, and the grid
        let source = crate::loaders::Source::Bytes { name: "building.ifc".into(), data: std::sync::Arc::new(bytes) };
        let back = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("read back");
        let mut names: Vec<String> = back.project.grids.iter().map(|g| g.name.clone()).collect();
        names.sort();
        assert_eq!(names.len(), 2, "{names:?}");
        let mut classes: Vec<String> = back.props.keys().filter_map(|&id| back.element_props(id).into_iter().find(|(k, _)| k == "IfcType").map(|(_, v)| v)).collect();
        classes.sort();
        classes.dedup();
        for class in ["IfcWall", "IfcSlab", "IfcColumn", "IfcBeam", "IfcDoor", "IfcWindow"] {
            assert!(classes.iter().any(|c| c == class), "{class} in {classes:?}");
        }
    }

    #[test]
    fn a_selected_wall_takes_a_build_up_and_keeps_it_in_ifcx() {
        use bim_core::{PlanarDef, Shape};
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
        let id = app.add_element("Wall", None, Shape::Planar(wall)).unwrap();
        app.select_modelled(id);
        assert_eq!(app.assignable(Role::Wall), vec![id]);
        assert!(app.assignable(Role::Floor).is_empty(), "a floor type does not fit a wall");
        assert_eq!(app.assign_build_up("wall.cavity-pir-360"), 1);
        let Shape::Planar(p) = &app.modeller.model.get(id).unwrap().shape else { panic!() };
        assert!((p.total_thickness() - 0.36).abs() < 1e-12 && p.build_up.as_ref().unwrap().id == "wall.cavity-pir-360");
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        // three solids (the cavity has none) in the colours of brick, PIR and sand-lime
        let parts = app.modeller.model.evaluate(id).unwrap();
        assert_eq!(parts.iter().map(|p| p.material.as_deref().unwrap()).collect::<Vec<_>>(), ["brick", "insulation-pir", "sand-lime"]);
        let scene = crate::app::modeller::viewer_model(&app.modeller.model, &[], &app.library);
        let colours: std::collections::HashSet<[u8; 4]> = scene.layers[0].colors.as_ref().unwrap().iter().copied().collect();
        assert!(colours.contains(&[205, 140, 115, 255]) && colours.contains(&[225, 220, 205, 255]), "{colours:?}");
        let props = scene.element_props(id.0);
        let prop = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(prop("Type").as_deref(), Some("Brickwork-air cavity-PIR insulation-sand-lime brick 360"));
        assert_eq!(prop("Layers").as_deref(), Some("brickwork 100, air cavity 40, PIR insulation 100, sand-lime brick 120"));
        // the definition, with its layers, goes into IFCX and comes back
        let definition: serde_json::Value = serde_json::from_str(&prop(crate::export::ifcx::DEFINITION).unwrap()).unwrap();
        let back: Vec<bim_core::Element> = serde_json::from_value(definition).unwrap();
        assert_eq!(back[0].shape, app.modeller.model.get(id).unwrap().shape);
    }

    #[test]
    fn a_selected_system_takes_a_system_type_with_its_layers() {
        use glam::DVec2;
        let mut app = App::default();
        app.new_model("Level 0");
        let s = SystemDef { start: DVec2::ZERO, end: DVec2::new(2.4, 0.0), base: 0.0, height: 2.7, spacing: DVec2::splat(1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), grid: None, division: None, pitch: 0.0 };
        let id = app.add_element("Curtain wall", None, Shape::System(s)).unwrap();
        app.select_modelled(id);
        assert_eq!(app.assignable_systems("system.timber-frame-140"), vec![id]);
        assert!(app.assignable_systems("system.ceiling-600x600").is_empty(), "a lying type does not fit an upright system");
        assert_eq!(app.assign_system_type("system.timber-frame-140"), 1);
        assert_eq!(app.selected_modelled(), vec![id], "it stays selected");
        // the frame's plates and studs at 600 and the service zone's battens, mineral wool in both,
        // plywood and gypsum boards of 1200, the membranes in courses of 1.5 m
        let parts = app.modeller.model.evaluate(id).unwrap();
        let count = |m: &str| parts.iter().filter(|p| p.material.as_deref() == Some(m)).count();
        assert_eq!((count("timber"), count("mineral-wool"), count("plywood"), count("gypsum-board")), (2 * 7, 2 * 4, 2, 2));
        assert_eq!((count("breather-membrane"), count("vapour-control-membrane")), (2, 2));
        let scene = crate::app::modeller::viewer_model(&app.modeller.model, &[], &app.library);
        let colours: HashSet<[u8; 4]> = scene.layers[0].colors.as_ref().unwrap().iter().copied().collect();
        assert!(colours.contains(&[222, 196, 150, 255]) && colours.contains(&[240, 240, 236, 255]), "{colours:?}");
        let props = scene.element_props(id.0);
        let prop = |k: &str| props.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(prop("Type").as_deref(), Some("Timber frame 38×140 c/c 600"));
        // the definition, with its type, goes into IFCX and comes back
        let definition: serde_json::Value = serde_json::from_str(&prop(crate::export::ifcx::DEFINITION).unwrap()).unwrap();
        let back: Vec<bim_core::Element> = serde_json::from_value(definition).unwrap();
        assert_eq!(back[0].shape, app.modeller.model.get(id).unwrap().shape);
    }
}
