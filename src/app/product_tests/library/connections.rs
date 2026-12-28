#![allow(dead_code)]
use suite_library::connections::*;
use crate::app::ext::*;
use suite_library::{Shelf};
use crate::app::kinds::modeller::type_follow::TypeRef;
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
    assert_eq!(per, [26, 4, 5, 1, 5, 4, 6, 16]);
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
    // (the join is of that type, and follows it)
    assert_eq!(stiffness(&app), (Some(25_000.0), Some(bim_core::Fixity::SemiRigid)));
    app.select_modelled(joint);
    let _ = app.update(Message::JoinType("steel.end-plate.m16-2x2".into()));
    assert_eq!(stiffness(&app), (None, Some(bim_core::Fixity::Rigid)));
    app.keep_model_history();
    let _ = app.update(Message::JoinType("steel.end-plate.m20-2x2".into()));
    assert_eq!(stiffness(&app), (Some(25_000.0), Some(bim_core::Fixity::SemiRigid)));
    let _ = app.update(Message::Undo);
    assert_eq!(stiffness(&app), (None, Some(bim_core::Fixity::Rigid)));
    app.select_modelled(joint);
    let _ = app.update(Message::JoinType("steel.end-plate.m20-2x2".into()));
    let field = suite_modeller::element_props::ElementField::Stiffness;
    let _ = app.update(Message::ElementField(field, "18000".into()));
    assert_eq!(stiffness(&app), (Some(18_000.0), Some(bim_core::Fixity::SemiRigid)));
    let _ = app.update(Message::ElementField(field, "".into()));
    assert_eq!(stiffness(&app), (None, Some(bim_core::Fixity::Rigid)));
    // its pane says that a join of the model is as it is, and another's that none is
    let joins = |app: &App, id: &str| app.type_use(TypeRef::Connection(id)).elements.len();
    for id in ["steel.end-plate.m20-2x2", "steel.fin-plate.m20-3"] {
        assert_eq!(joins(&app, id), 0, "{id} is of a stiffness or a plate of its own");
    }
    app.connection_update(ConnectionMessage::Pick("steel.end-plate.m20-2x2".into()));
    app.connection_update(ConnectionMessage::Typed(Field::Stiffness, "".into()));
    assert_eq!(joins(&app, "steel.end-plate.m20-2x2"), 1);
    // a key the library lacks, and a cut's type on a join of members, change nothing
    let _ = app.update(Message::JoinType("steel.no-such".into()));
    let _ = app.update(Message::JoinType("services.penetration".into()));
    assert_eq!(kind_now(&app), ConnectionKind::EndPlate(EndPlate::default()));
    // the join's properties have the picker (what a pick list shows is not text a test finds)
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 200.0), app.join_type_picker(app.theme.palette(), Language::English, &ConnectionDef::new(kind_now(&app), column, beam)));
    assert!(pane.find("Type of the library").is_ok());
}

#[test]
fn the_joins_of_a_type_follow_it_in_one_step_and_one_with_sizes_of_its_own_does_not() {
    let mut app = App::default();
    app.new_model("Level 0");
    // (high enough for the three bolts of the type)
    let member = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0 });
    let column = app.add_element("Column", None, member(DVec3::ZERO, DVec3::new(0.0, 0.0, 9.0))).unwrap();
    let joints = [2.0, 5.0, 8.0].map(|z| {
        let beam = app.add_element("Beam", None, member(DVec3::new(0.0, 0.0, z), DVec3::new(4.0, 0.0, z))).unwrap();
        let made = app.modeller.model.connections_of(beam).map(|e| e.id).next();
        made.unwrap_or_else(|| app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, column, beam))).unwrap())
    });
    let join = |app: &App, k: usize| match &app.modeller.model.get(joints[k]).expect("the join").shape {
        Shape::Connection(c) => c.clone(),
        _ => panic!("no join"),
    };
    let thick = |app: &App, k: usize| match join(app, k).kind {
        ConnectionKind::FinPlate(p) => p.thickness,
        other => panic!("{other:?}"),
    };
    let id = "steel.fin-plate.m20-3";
    // the first is given the type; the second has a plate just like it that no type was picked
    // for; the third is given the type and then a plate of its own
    app.select_modelled(joints[0]);
    let _ = app.update(Message::JoinType(id.into()));
    let mut like = app.modeller.model.get(joints[1]).cloned().unwrap();
    like.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::FinPlate(FinPlate::default()), ..join(&app, 1) });
    app.modeller.model.replace(like).unwrap();
    app.select_modelled(joints[2]);
    let _ = app.update(Message::JoinType(id.into()));
    assert_eq!(join(&app, 2).type_id.as_deref(), Some(id));
    let _ = app.update(Message::ElementField(suite_modeller::element_props::ElementField::PlateThickness, "0.014".into()));
    assert_eq!((thick(&app, 2), join(&app, 2).type_id), (0.014, None), "it lets its type go");
    assert_eq!((join(&app, 0).type_id.as_deref(), join(&app, 1).type_id), (Some(id), None));
    assert_eq!(app.type_use(TypeRef::Connection(id)).elements, [joints[0], joints[1]]);

    // the type gets a thicker plate: the two that are of it get it too
    app.keep_model_history();
    let _ = app.update(Message::Connection(ConnectionMessage::Pick(id.into())));
    let _ = app.update(Message::Connection(ConnectionMessage::Typed(Field::Thickness, "12".into())));
    assert_eq!([0, 1, 2].map(|k| thick(&app, k)), [0.012, 0.012, 0.014]);
    assert_eq!(join(&app, 1).type_id.as_deref(), Some(id), "it follows from now on");
    {
        let (p, l) = (app.theme.palette(), Language::English);
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 900.0), app.connection_pane(p, l, &app.library, Shelf::Project));
        assert!(pane.find("Elements of this type in the model: 2. They follow a change of the type.").is_ok());
    }
    // one step takes back the type and its joins
    let _ = app.update(Message::Undo);
    assert_eq!(app.library.connection_type(id).unwrap().recipe, kind_recipe(FinPlate::default()));
    assert_eq!([0, 1, 2].map(|k| thick(&app, k)), [0.01, 0.01, 0.014]);
    let _ = app.update(Message::Redo);
    assert_eq!([0, 1, 2].map(|k| thick(&app, k)), [0.012, 0.012, 0.014]);

    // a plate that does not fit the beams leaves the joins as they were, and the pane says so
    let _ = app.update(Message::Connection(ConnectionMessage::Pick(id.into())));
    let _ = app.update(Message::Connection(ConnectionMessage::Typed(Field::Rows, "12".into())));
    assert_eq!([0, 1].map(|k| thick(&app, k)), [0.012, 0.012]);
    assert_eq!((app.follow_refused.len(), app.type_use(TypeRef::Connection(id)).stale.len()), (2, 2));
    // with one that fits they are of the type again
    let _ = app.update(Message::Connection(ConnectionMessage::Typed(Field::Rows, "2".into())));
    assert!(app.follow_refused.is_empty() && app.type_use(TypeRef::Connection(id)).stale.is_empty());

    // it is in the project's file with the join
    let kept = serde_json::to_value(app.modeller.model.get(joints[0]).unwrap()).unwrap();
    assert_eq!(serde_json::from_value::<bim_core::Element>(kept).unwrap().shape, app.modeller.model.get(joints[0]).unwrap().shape);
}

#[test]
fn a_timber_frame_masonry_and_a_finish_have_joints_of_their_own() {
    use bim_core::element::PlanarForm;
    use bim_core::PlanarDef;
    use bim_library::connection::EdgeFinish;
    use glam::DVec2;
    let mut app = App::default();
    app.new_model("Level 0");
    let wall = |start: DVec2, end: DVec2| Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base: 0.0, height: 3.0 }, thickness: 0.1, openings: Vec::new(), build_up: None });
    let a = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::new(5.0, 0.0))).unwrap();
    let b = app.add_element("Wall", None, wall(DVec2::new(5.0, 0.0), DVec2::new(5.0, 4.0))).unwrap();
    let join = app.modeller.model.connections_of(b).map(|e| e.id).next();
    let join = join.unwrap_or_else(|| app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Mitre, a, b))).unwrap());
    let made = |app: &App| match &app.modeller.model.get(join).unwrap().shape {
        Shape::Connection(c) => c.clone(),
        _ => panic!("a join"),
    };
    // how long the wall is that stops at the other
    let length = |app: &App| {
        let parts = app.modeller.model.evaluate(made(app).secondary).unwrap();
        let points = || parts.iter().flat_map(|p| p.solid.positions.iter().copied());
        let size = points().reduce(DVec3::max).unwrap() - points().reduce(DVec3::min).unwrap();
        size.x.max(size.y)
    };
    app.select_modelled(join);
    let _ = app.update(Message::JoinType("planar.square".into()));
    assert_eq!(made(&app).kind, ConnectionKind::Butt);
    let through = length(&app);
    // every joint between walls is what the kernel makes: the wall that stops keeps the joint free
    let ids: Vec<(String, f64)> = app.library.connection_types.iter().filter(|t| matches!(t.family, Family::TimberFrame | Family::Masonry | Family::Finish)).filter_map(|t| match t.recipe {
        Recipe::LineJoin { finish: EdgeFinish::Square, gap: Some(gap), .. } => Some((t.id.clone(), gap)),
        _ => None,
    }).collect();
    assert!(ids.len() >= 6, "{ids:?}");
    for (id, gap) in ids {
        app.select_modelled(join);
        let _ = app.update(Message::JoinType(id.clone()));
        assert_eq!(app.modeller.refusal, None, "{id}");
        assert!((through - length(&app) - gap).abs() < 1e-6, "{id}: {through} {}", length(&app));
        assert_eq!(line_type_of(&app.library, &made(&app)).map(|t| t.id.as_str()), Some(id.as_str()));
    }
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
    app.library.add_connection_type(ConnectionType::new("project.prefab", Family::Planar, Between::Planars, Recipe::LineJoin { finish: Finish::Square, bevel: None, gap: Some(0.02), rebate: None, core: false, wrapped: false, post: None })).unwrap();
    let _ = app.update(Message::JoinType("project.prefab".into()));
    assert_eq!((now(&app).finish(), now(&app).line.gap), (EdgeFinish::Square, Some(0.02)));
    assert_eq!(line_type_of(&app.library, &now(&app)).map(|t| t.id.as_str()), Some("project.prefab"));
    // one that lets them into each other core to core, with a post along the edge: the layers that
    // carry are found in the walls, and a change of the type goes on to the join
    let into = |post| Recipe::LineJoin { finish: Finish::Square, bevel: None, gap: None, rebate: None, core: true, wrapped: false, post: Some([post, post]) };
    app.library.add_connection_type(ConnectionType::new("project.core", Family::Planar, Between::Planars, into(0.05))).unwrap();
    app.keep_model_history();
    let _ = app.update(Message::JoinType("project.core".into()));
    let side = |app: &App| match now(app).edge.map(|e| e.profile) {
        Some(bim_core::ProfileDef::Rectangle { width, .. }) => Some(width),
        _ => None,
    };
    assert_eq!((now(&app).line.core, now(&app).line.gap, side(&app)), (Some([0, 0]), None, Some(0.05)), "{:?}", app.modeller.refusal);
    app.library.connection_types.iter_mut().find(|t| t.id == "project.core").unwrap().recipe = into(0.06);
    app.follow_type(crate::app::kinds::modeller::type_follow::TypeRef::Connection("project.core"));
    assert_eq!((side(&app), now(&app).type_id.as_deref()), (Some(0.06), Some("project.core")));
    // a post of its own lets the type go; back, it is of it again
    app.keep_model_history();
    let _ = app.update(Message::JoinEdge(false));
    assert_eq!((side(&app), now(&app).type_id), (None, None));
    let _ = app.update(Message::Undo);
    assert_eq!((side(&app), now(&app).type_id.as_deref()), (Some(0.06), Some("project.core")));
    app.select_modelled(join);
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

#[test]
fn a_connector_of_the_catalogue_is_a_type_of_the_general_library_and_its_sizes_are_typed_in_the_project() {
    use bim_library::joint::Param;
    let mut app = App::default();
    let (p, l) = (app.theme.palette(), Language::English);
    let key = "steel.end-plate.flush";
    let entry = bim_library::joint::entry(key).unwrap();
    let general = suite_library::general();
    assert_eq!(app.connection_tiles(p, l, general, Family::Steel).len(), 26 + 112);
    app.connection_update(ConnectionMessage::Pick(key.into()));
    {
        let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 1600.0), app.connection_pane(p, l, general, Shelf::General));
        for shown in [entry.en.as_str(), "steel · Beam to column flange", "Plate thickness", "Take into the project"] {
            assert!(pane.find(shown).is_ok(), "{shown}");
        }
    }
    app.connection_update(ConnectionMessage::Take(Shelf::General, key.into()));
    let of = |app: &App| match app.library.connection_type(key).expect("taken").recipe {
        Recipe::Joint(j) => j,
        other => panic!("{other:?}"),
    };
    assert_eq!(of(&app), entry.joint);
    app.connection_update(ConnectionMessage::Typed(Field::Size(Param::Thickness), "25".into()));
    // the hole follows the bolt, and a class is one of a list
    app.connection_update(ConnectionMessage::Typed(Field::Size(Param::Bolt), "24".into()));
    app.connection_update(ConnectionMessage::Typed(Field::Size(Param::BoltGrade), "3".into()));
    assert_eq!([Param::Thickness, Param::Bolt, Param::Hole].map(|p| of(&app).shown(p)), [25.0, 24.0, 26.0]);
    assert_eq!(of(&app).says(Param::BoltGrade, Lang::En), "10.9");
    // what no plate can be stays in the field, with why
    app.connection_update(ConnectionMessage::Typed(Field::Size(Param::Thickness), "250".into()));
    assert_eq!((of(&app).shown(Param::Thickness), app.connection_view.draft.clone(), app.connection_view.refused.is_some()), (25.0, Some((Field::Size(Param::Thickness), "250".to_string())), true));
    let mut pane = crate::app::test_ui_of(iced::Size::new(340.0, 2400.0), app.connection_pane(p, l, &app.library, Shelf::Project));
    assert!(pane.find("Plate thickness (mm)").is_ok() && pane.find("Bolt class").is_ok() && pane.find("Copy").is_ok());
    // it is none of the types of a plain join of two members
    assert!(for_join(&app.library, &ConnectionKind::Butt).all(|t| t.id != key));
}

#[test]
fn a_type_made_of_steps_is_changed_in_the_library_and_its_joins_follow() {
    use crate::app::kinds::library::connections::StepField;
    use bim_library::steps::{Act, Repeat, Size, Step};
    let mut app = App::default();
    let member = |a: DVec3, b: DVec3| Shape::Linear(LinearDef { role: Default::default(), start: a, end: b, profile: ProfileDef::Rectangle { width: 0.2, height: 0.2 }, roll: 0.0 });
    let post = app.add_element("Post", None, member(DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0))).unwrap();
    let beam = app.add_element("Beam", None, member(DVec3::new(0.0, 0.0, 2.0), DVec3::new(2.0, 0.0, 2.0))).unwrap();
    let existing = app.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if c.joins(beam))).map(|e| e.id);
    let joint = existing.unwrap_or_else(|| app.add_element("Joint", None, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, post, beam))).unwrap());
    let volume = |app: &App, id| app.modeller.model.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
    app.select_modelled(joint);
    app.keep_model_history();
    let _ = app.update(Message::JoinType("timber.housed".into()));
    assert!(app.modeller.refusal.is_none(), "{:?}", app.modeller.refusal);
    near(volume(&app, beam), 1.92 * 0.04);
    near(volume(&app, post), 0.12 - 0.02 * 0.04);
    let _ = app.update(Message::Undo);
    near(volume(&app, beam), 1.9 * 0.04);
    let _ = app.update(Message::Redo);
    // the end typed deeper in the library: the beam follows; what is no size stays in the field
    app.connection_update(ConnectionMessage::Pick("timber.housed".into()));
    app.connection_update(ConnectionMessage::Typed(Field::Step(0, StepField::Gap), "wide".into()));
    assert!(app.connection_view.draft.is_some());
    app.connection_update(ConnectionMessage::Typed(Field::Step(0, StepField::Gap), "-15".into()));
    near(volume(&app, beam), 1.915 * 0.04);
    // a block more is a part of the join
    app.connection_update(ConnectionMessage::AddStep(Step::Block { at: [Size::of(0.05), Size::NONE, Size::high(-0.5, -0.02)], size: [Size::of(0.1), Size::wide(1.0, 0.0), Size::of(0.04)], act: Act::Part, material: None, repeat: Repeat::default() }));
    near(volume(&app, joint), 0.1 * 0.2 * 0.04);
    app.connection_update(ConnectionMessage::RemoveStep(2));
    assert!(app.modeller.model.evaluate(joint).unwrap().is_empty());
    let library = app.library.connection_type("timber.housed").unwrap();
    assert_eq!(library.steps.len(), 2);
    // the pane shows its steps
    let mut ui = crate::app::test_ui_of(iced::Size::new(340.0, 1200.0), app.connection_pane(app.theme.palette(), Language::English, &app.library, Shelf::Project));
    for word in ["Steps", "1. End", "Gap to the face", "2. Block", "Size: out, across, up", "+ Bolt"] {
        assert!(ui.find(word).is_ok(), "{word}");
    }
    drop(ui);
    // what is done with a block is picked from a list (what a pick list shows is not text a test
    // finds): taken out of the one that runs through, and then a part of the join instead
    let act = |app: &App| match &app.library.connection_type("timber.housed").unwrap().steps[1] {
        Step::Block { act, .. } => *act,
        other => panic!("{other:?}"),
    };
    assert_eq!((act(&app), act(&app).names().1), (Act::TakeThrough, "taken out of the one running through"));
    near(volume(&app, post), 0.12 - 0.02 * 0.04);
    app.connection_update(ConnectionMessage::StepAct(1, Act::Part));
    assert_eq!(act(&app), Act::Part);
    near(volume(&app, post), 0.12);
    near(volume(&app, joint), 0.02 * 0.04);
}
