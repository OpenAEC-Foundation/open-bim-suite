//! The modelling commands of a script or an AI agent (`suite_modeller::commands`).

use super::modeller::modeller_lib::modelling;
use crate::app::crew_play::CrewExt;
use crate::app::{App, Message};
use bim_core::{ElementId, Shape};
use serde_json::{json, Value};

fn ready() -> App {
    let mut app = modelling();
    app.modeller.in_modeller = true;
    app
}

/// Runs `commands` as a client's call does: through the message, so the history sees one step.
fn send(app: &mut App, commands: Value) -> Result<Value, String> {
    let (call, rx) = crate::remote::RemoteCall::new("model_run", json!({ "commands": commands }));
    let _ = app.update(Message::Remote(call));
    rx.try_recv().expect("answered at once")
}

fn count(app: &App, class: &str) -> usize {
    app.modeller.model.iter().filter(|e| e.class() == class).count()
}

#[test]
fn a_building_goes_in_with_one_call_and_is_one_step_to_take_back() {
    let mut app = ready();
    let answer = send(&mut app, json!([
        { "id": "model.level", "params": { "levels": [{ "name": "First", "elevation": 3.0 }, { "name": "Roof", "elevation": 6.0 }] } },
        { "id": "model.grid", "params": { "x": [0, 5, 10], "y": [0, 8] } },
        { "id": "model.add", "as": "walls", "params": { "kind": "wall", "level": "Level 0", "width": 0.3, "at": [[0, 0], [10, 0], [10, 8], [0, 8]], "closed": true } },
        { "id": "model.add", "as": "windows", "params": { "kind": "window", "in": "$walls.0", "at": [2, 5, 8], "width": 1.0 } },
        { "id": "model.add", "as": "door", "params": { "kind": "door", "at": [10, 4], "level": "Level 0" } },
        { "id": "model.add", "as": "floor", "params": { "kind": "floor", "level": "Level 0", "at": [0, 0, 10, 8], "holes": [1, 1, 2, 3] } },
        { "id": "model.add", "as": "columns", "params": { "kind": "column", "level": "Level 0", "type": "HEA200", "at": [[3, 4], [7, 4, 90]] } },
        { "id": "model.copy", "params": { "elements": ["$walls", "$windows", "$floor", "$columns"], "levels": ["First"] } }
    ])).unwrap();
    assert_eq!((count(&app, "IfcWall"), count(&app, "IfcWindow"), count(&app, "IfcDoor"), count(&app, "IfcColumn"), count(&app, "IfcSlab")), (8, 6, 1, 4, 2), "{answer}");
    assert_eq!(app.modeller.model.grids().iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "A", "B"]);
    // the walls stand up to the next level, and those of the copy to the one above that
    let grid = app.modeller.model.grid;
    let level = |name: &str| app.document.levels().iter().find(|l| l.name == name).unwrap().path.clone();
    for (on, to, foot) in [("Level 0", "First", 0.0), ("First", "Roof", 3.0)] {
        let walls: Vec<_> = app.modeller.model.iter().filter(|e| e.shape.is_wall() && e.level.as_deref() == Some(&level(on))).collect();
        assert_eq!(walls.len(), 4);
        assert!(walls.iter().all(|w| w.top.as_ref().unwrap().level == level(to) && suite_modeller::tops::base_and_top(&w.shape_in_project(&grid)) == Some((foot, foot + 3.0))));
    }
    // the windows cut the first wall, and it is shown
    let first = app.modeller.model.iter().find(|e| e.shape.is_wall()).unwrap().id;
    assert_eq!(app.modeller.model.standing_in(first).len(), 3);
    assert!(app.model.as_ref().unwrap().layers.iter().any(|l| !l.positions.is_empty()));
    // all of it is one step
    let _ = app.update(Message::Undo);
    assert!(app.modeller.model.is_empty() && app.modeller.model.grids().is_empty() && app.document.levels().len() == 1);
}

#[test]
fn an_object_of_the_library_is_placed_by_its_type() {
    let mut app = ready();
    send(&mut app, json!([
        { "id": "model.add", "params": { "kind": "object", "type": "object.luminaire", "at": [[1, 1], [3, 1, 90]] } },
        { "id": "model.add", "params": { "kind": "object", "type": "object.thermostat", "at": [5, 1] } },
        { "id": "model.add", "params": { "kind": "object", "width": 1.0, "depth": 1.0, "height": 1.0, "at": [7, 1] } }
    ])).unwrap();
    assert_eq!((count(&app, "IfcLightFixture"), count(&app, "IfcUnitaryControlElement"), app.modeller.model.iter().count()), (2, 1, 4));
    // as large as its type, at the height the type says, with the connectors of the type
    let grid = app.modeller.model.grid;
    let thermostat = app.modeller.model.iter().find(|e| e.class() == "IfcUnitaryControlElement").unwrap();
    let of = app.library.object_type("object.thermostat").unwrap();
    let bim_core::Shape::Point(p) = thermostat.shape_in_project(&grid) else { panic!() };
    assert_eq!((p.size.to_array(), p.at.z, thermostat.object_type.as_deref()), (of.size, of.base, Some("object.thermostat")));
    assert!(!thermostat.type_connectors.is_empty() && thermostat.name.starts_with(of.names.get(bim_library::Lang::En)), "{}", thermostat.name);
    // the type says the size
    let wrong = send(&mut app, json!([{ "id": "model.add", "params": { "kind": "object", "type": "object.luminaire", "width": 2.0, "at": [1, 3] } }]));
    assert!(wrong.is_err_and(|e| e.contains("says its size")));
}

/// Runs one modelling command as a client gives them one by one (see `remote::commands::carry`).
fn one(app: &mut App, id: &str, params: Value) -> Result<Value, String> {
    let (call, rx) = crate::remote::RemoteCall::new("model_run", json!({ "commands": [{ "id": id, "params": params }], (crate::remote::LATER): true }));
    let _ = app.update(Message::Remote(call));
    rx.try_recv().expect("answered at once")
}

#[test]
fn commands_given_one_by_one_are_shown_once_and_each_is_a_step() {
    let mut app = ready();
    let shown = app.remote.shown_anew;
    for k in 0..30 {
        let made = one(&mut app, "model.add", json!({ "kind": "wall", "level": "Level 0", "width": 0.2, "at": [0, k, 8, k] })).unwrap();
        assert_eq!(made["results"][0]["count"], 1);
        // (what the link and the frames of the window ask meanwhile does not wait for it)
        let _ = app.update(Message::Tick);
    }
    assert_eq!((app.remote.shown_anew, count(&app, "IfcWall")), (shown, 30), "it is in the model, and shown later");
    // a later one names what an earlier one made, and one that is refused leaves the others
    let listed = one(&mut app, "model.list", json!({ "kind": "wall" })).unwrap();
    assert_eq!(listed["results"][0]["total"], 30);
    assert!(one(&mut app, "model.add", json!({ "kind": "wall", "level": "Nowhere", "at": [0, 0, 1, 0] })).is_err());
    assert_eq!((app.remote.shown_anew, count(&app, "IfcWall")), (shown, 30));
    // whatever is asked next finds all of it shown, made anew once
    let state = ask(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(app.remote.shown_anew, shown + 1);
    assert!(app.model.as_ref().unwrap().layers.iter().map(|l| l.elements.len()).sum::<usize>() >= 30, "{state}");
    // each is a step of its own to take back, and showing them is none
    let _ = app.update(Message::Undo);
    assert_eq!(count(&app, "IfcWall"), 29);
    let _ = app.update(Message::Redo);
    assert_eq!(count(&app, "IfcWall"), 30);
    for _ in 0..30 {
        let _ = app.update(Message::Undo);
    }
    assert!(app.modeller.model.is_empty() && !app.can_undo());
}

#[test]
fn work_that_waits_is_shown_after_a_moment_by_itself_and_taken_up_by_the_crew() {
    let mut app = ready();
    app.remote.enabled = true;
    for x in [0, 4] {
        one(&mut app, "model.add", json!({ "kind": "column", "level": "Level 0", "type": "HEA200", "at": [x, 0] })).unwrap();
    }
    assert!(app.remote.unshown.is_some() && !app.crew.busy());
    let shown = app.remote.shown_anew;
    let _ = app.update(Message::ShowWaiting);
    std::thread::sleep(std::time::Duration::from_millis(80));
    let _ = app.update(Message::ShowWaiting);
    assert_eq!((app.remote.shown_anew, app.remote.unshown.is_none()), (shown + 1, true));
    assert!(app.crew.busy() && hidden(&app) >= 2, "the crew puts both in their place");
    // nothing waits any more: nothing is made again
    let _ = app.update(Message::ShowWaiting);
    assert_eq!(app.remote.shown_anew, shown + 1);
}

#[test]
fn a_list_is_shown_once_however_long_it_is() {
    let mut app = ready();
    let shown = app.remote.shown_anew;
    let list: Vec<Value> = (0..40).map(|k| json!({ "id": "model.add", "params": { "kind": "wall", "level": "Level 0", "width": 0.2, "at": [0, k, 8, k] } })).collect();
    send(&mut app, json!(list)).unwrap();
    assert_eq!((app.remote.shown_anew, count(&app, "IfcWall")), (shown + 1, 40));
}

#[test]
fn a_command_of_several_steps_is_one_and_a_refused_one_leaves_nothing() {
    let mut app = ready();
    let level = app.document.levels()[0].path.clone();
    app.document.add_plan_of(&level, crate::document::PlanKind::Floor, "plan").unwrap();
    let plan = app.document.plans()[0].name.clone();
    ask(&mut app, "drawings", json!({ "action": "new_sheet", "name": "Plans" })).unwrap();
    ask(&mut app, "place_view", json!({ "sheet": "Plans", "view": plan })).unwrap();
    let placed = |app: &App| app.document.sheets().iter().find(|s| s.name == "Plans").map(|s| s.views.iter().map(|v| (v.at, v.scale)).collect::<Vec<_>>());
    let before = placed(&app);
    let steps = app.step_mark().0;
    ask(&mut app, "place_view", json!({ "sheet": "Plans", "view": plan, "at": [120, 80], "scale": 200 })).unwrap();
    assert_ne!(placed(&app), before);
    assert_eq!(app.step_mark().0, steps + 1, "moved and scaled in one step");
    let _ = app.update(Message::Undo);
    assert_eq!(placed(&app), before);
    let _ = app.update(Message::Redo);
    assert_ne!(placed(&app), before);
    // undone and made again by command, which says whether there was something
    let undone = ask(&mut app, "undo", json!({})).unwrap();
    assert_eq!((undone["undone"].as_bool(), placed(&app) == before), (Some(true), true));
    let redone = ask(&mut app, "redo", json!({})).unwrap();
    assert_eq!((redone["redone"].as_bool(), placed(&app) != before, app.step_mark().0), (Some(true), true, steps + 1));
    assert_eq!(ask(&mut app, "redo", json!({})).unwrap()["redone"], false);
    // a list that is refused halfway leaves its levels, its plans and its elements away
    let was = (app.modeller.model.clone(), app.document.levels().len(), app.document.plans().len(), app.step_mark());
    let why = send(&mut app, json!([
        { "id": "model.level", "params": { "levels": [{ "name": "First", "elevation": 3.0 }] } },
        { "id": "model.add", "params": { "kind": "wall", "level": "First", "at": [0, 0, 5, 0] } },
        { "id": "model.add", "params": { "kind": "wall", "level": "Second", "at": [0, 0, 5, 0] } },
    ])).unwrap_err();
    assert!(why.contains("command 3") && why.contains("Nothing was changed"), "{why}");
    assert!(app.modeller.model == was.0 && (app.document.levels().len(), app.document.plans().len(), app.step_mark()) == (was.1, was.2, was.3));
}

#[test]
fn a_parameter_that_would_be_left_out_in_silence_is_refused() {
    let mut app = ready();
    send(&mut app, json!([
        { "id": "model.level", "params": { "levels": [{ "name": "First", "elevation": 3.0 }] } },
        { "id": "model.add", "params": { "kind": "wall", "level": "Level 0", "at": [0, 0, 8, 0] } },
    ])).unwrap();
    let was = (app.modeller.model.clone(), app.document.levels().len());
    let id = app.modeller.model.iter().next().unwrap().id.0;
    for (command, params, said) in [
        ("model.level", json!({ "levels": [{ "name": "Roof", "elevation": 6.0, "hight": 3 }] }), "hight"),
        ("model.grid", json!({ "x": [0, 5], "y": [0, 8], "lines": "A" }), "lines"),
        ("model.grid", json!({ "lines": [{ "label": "A", "at": [0, 0, 5, 0] }] }), "label"),
        ("model.add", json!({ "kind": "stair", "level": "Level 0", "at": [0, 0, 4, 0], "railing": "no" }), "railing"),
        ("model.add", json!({ "kind": "wall", "level": "Level 0", "at": [0, 2, 8, 2], "slope": 30 }), "slope is only of"),
        ("model.add", json!({ "kind": "floor", "level": "Level 0", "at": [0, 0, 8, 8], "sill": 0.9 }), "sill is only of"),
        ("model.add", json!({ "kind": "roof", "level": "Level 0", "at": [0, 0, 8, 8], "slope": 30, "edge": 4 }), "there is no edge 4"),
        ("model.add", json!({ "kind": "roof", "level": "Level 0", "at": [0, 0, 8, 8], "edge": 1 }), "goes with slope"),
        ("model.copy", json!({ "elements": id, "levels": ["First"], "by": [1, 0] }), "not both"),
        ("model.copy", json!({ "elements": id, "by": [0, 1], "times": 2.5 }), "times"),
        ("model.change", json!({ "elements": id }), "nothing to change"),
        ("model.change", json!({ "elements": id, "finish": { "outside": 5 } }), "finish"),
    ] {
        let why = send(&mut app, json!([{ "id": command, "params": params }])).expect_err(&format!("{command} {params}"));
        assert!(why.contains(said) && why.contains("Nothing was changed"), "{command} {params}: {why}");
        assert!(app.modeller.model == was.0 && app.document.levels().len() == was.1);
    }
    assert!(send(&mut app, json!([{ "id": "model.add", "as": 5, "params": { "kind": "wall", "at": [0, 0, 5, 0] } }])).unwrap_err().contains("as is a string"));
    // and so is a value of another kind in the commands that are not of the list
    for (command, args) in [
        ("openings", json!({ "action": "around", "elements": ["door"] })),
        ("groups", json!({ "action": "make", "elements": [id, "x"] })),
        ("reinforce", json!({ "elements": [id], "cover": "30" })),
        ("reinforce", json!({ "elements": [id], "bottom": [8] })),
        ("select", json!({ "id": id, "add": "yes" })),
    ] {
        assert!(ask(&mut app, command, args.clone()).is_err(), "{command} {args}");
        assert!(app.modeller.model == was.0);
    }
}

#[test]
fn a_list_can_be_tried_without_changing_anything() {
    let mut app = ready();
    let list = json!([
        { "id": "model.level", "params": { "levels": [{ "name": "First", "elevation": 3.0 }] } },
        { "id": "model.add", "as": "walls", "params": { "kind": "wall", "level": "Level 0", "width": 0.37, "at": [[0, 0], [10, 0], [10, 8]] } }
    ]);
    let before = (app.modeller.model.clone(), app.library.clone(), app.document.levels().len());
    let (call, rx) = crate::remote::RemoteCall::new("model_run", json!({ "commands": list, "dry": true }));
    let _ = app.update(Message::Remote(call));
    let tried = rx.try_recv().unwrap().unwrap();
    assert_eq!(tried["dry"], true);
    assert_eq!(tried["results"][1]["count"], 2);
    assert!(app.modeller.model == before.0 && app.library == before.1 && app.document.levels().len() == before.2);
    // done for real it makes the same
    assert_eq!(send(&mut app, list).unwrap()["results"], tried["results"]);
}

#[test]
fn a_wall_is_finished_by_the_name_of_a_material() {
    let mut app = ready();
    let name = app.library.materials[0].name(bim_library::Lang::En).to_string();
    send(&mut app, json!([
        { "id": "model.add", "as": "wall", "params": { "kind": "wall", "at": [[0, 0], [5, 0]] } },
        { "id": "model.change", "params": { "elements": ["$wall"], "finish": { "outside": name } } }
    ])).unwrap();
    assert_eq!(app.modeller.model.iter().next().unwrap().paint.len(), 1);
    let id = app.modeller.model.iter().next().unwrap().id.0;
    assert!(send(&mut app, json!([{ "id": "model.change", "params": { "elements": [id], "finish": { "top": name } } }])).is_err());
    send(&mut app, json!([{ "id": "model.change", "params": { "elements": [id], "finish": { "outside": null } } }])).unwrap();
    assert!(app.modeller.model.iter().next().unwrap().paint.is_empty());
}

#[test]
fn ducts_and_pipes_are_added_and_changed_by_their_type() {
    let mut app = ready();
    let run = |app: &App, at: usize| {
        let e = app.modeller.model.iter().filter(|e| matches!(e.shape, bim_core::Shape::Linear(_))).nth(at).unwrap();
        let bim_core::Shape::Linear(l) = &e.shape else { unreachable!() };
        (e.service_type.clone().unwrap_or_default(), l.profile.name())
    };
    let oval = |app: &App, at: usize| matches!(&app.modeller.model.iter().nth(at).unwrap().shape, bim_core::Shape::Linear(l) if matches!(&l.profile, bim_core::ProfileDef::Catalogue { shape, .. } if shape.is_flat_oval()));
    send(&mut app, json!([
        { "id": "model.add", "params": { "kind": "duct", "type": "duct.oval-galvanised", "width": 0.321, "depth": 0.125, "at": [0, 0, 5, 0] } },
        { "id": "model.add", "params": { "kind": "duct", "type": "duct.spiral-galvanised", "width": 0.25, "at": [0, 3, 5, 3] } },
        { "id": "model.add", "params": { "kind": "duct", "width": 0.4, "depth": 0.2, "at": [0, 6, 5, 6] } }
    ])).unwrap();
    assert!(oval(&app, 0));
    assert_eq!(run(&app, 0), ("duct.oval-galvanised".to_string(), "321×125".to_string()));
    assert_eq!(run(&app, 1), ("duct.spiral-galvanised".to_string(), "Ø250".to_string()));
    // a size that is not made is refused with the nearest one
    let why = send(&mut app, json!([{ "id": "model.add", "params": { "kind": "duct", "type": "duct.spiral-galvanised", "width": 0.255, "at": [0, 9, 5, 9] } }])).unwrap_err();
    assert!(why.contains("not made in this size") && why.contains("250"), "{why}");
    // the type of a run that is there: its own size, or the nearest of the series
    send(&mut app, json!([
        { "id": "model.change", "params": { "elements": [3], "type": "duct.oval-galvanised" } },
        { "id": "model.change", "params": { "elements": [1], "type": "duct.spiral-galvanised", "width": 0.2 } }
    ])).unwrap();
    assert!(oval(&app, 2) && run(&app, 2).0 == "duct.oval-galvanised");
    assert_eq!(run(&app, 0), ("duct.spiral-galvanised".to_string(), "Ø200".to_string()));
}

#[test]
fn a_list_with_a_refused_command_changes_nothing_and_says_which() {
    let mut app = ready();
    let before = (app.modeller.model.clone(), app.document.levels().to_vec(), app.library.clone());
    let wall = json!({ "id": "model.add", "as": "w", "params": { "kind": "wall", "at": [0, 0, 5, 0] } });
    for (bad, says) in [
        (json!({ "id": "model.add", "params": { "kind": "window", "in": "$w", "at": [4.9] } }), "does not fit"),
        (json!({ "id": "model.add", "params": { "kind": "wall", "at": [0, 0, 0, 0] } }), "place 1"),
        (json!({ "id": "model.add", "params": { "kind": "wall", "at": [0, 0, 5, 0], "thickness": 0.2 } }), "unknown parameter thickness"),
        (json!({ "id": "model.add", "params": { "kind": "wal", "at": [0, 0, 5, 0] } }), "unknown kind wal"),
        (json!({ "id": "model.add", "params": { "kind": "wall", "level": "Attic", "at": [0, 0, 5, 0] } }), "no level Attic"),
        (json!({ "id": "model.add", "params": { "kind": "beam", "type": "HEA999", "at": [0, 0, 5, 0] } }), "no type HEA999"),
        (json!({ "id": "model.delete", "params": { "elements": "$x" } }), "$x"),
        (json!({ "id": "model.delete", "params": { "elements": [999] } }), "no element 999"),
        (json!({ "id": "model.paint" }), "unknown command"),
    ] {
        let why = send(&mut app, json!([{ "id": "model.level", "params": { "levels": [{ "name": "Up", "elevation": 3 }] } }, wall, bad])).unwrap_err();
        assert!(why.contains("command 3") && why.contains(says) && why.contains("Nothing was changed"), "{why}");
        assert!(app.modeller.model == before.0 && app.document.levels() == before.1.as_slice() && app.library == before.2);
    }
}

#[test]
fn elements_are_changed_moved_listed_and_deleted_by_command() {
    let mut app = ready();
    let made = send(&mut app, json!([
        { "id": "model.add", "as": "w", "params": { "kind": "wall", "at": [[0, 0, 5, 0], [0, 4, 5, 4]] } },
        { "id": "model.add", "params": { "kind": "window", "in": "$w.0", "at": [2.5] } },
        { "id": "model.add", "as": "b", "params": { "kind": "beam", "type": "ipe 200", "at": [0, 2, 2.5, 5, 2, 2.5] } }
    ])).unwrap();
    assert_eq!(made["results"][0], json!({ "ids": "1..2", "count": 2 }));
    let answer = send(&mut app, json!([
        { "id": "model.move", "params": { "elements": [1], "by": [0, 1] } },
        { "id": "model.change", "params": { "elements": "1..2", "width": 0.35, "height": 2.4 } },
        { "id": "model.change", "params": { "elements": [4], "type": "HEB200" } },
        { "id": "model.list", "params": { "kind": "wall" } },
        { "id": "model.list", "params": { "kind": "beam" } }
    ])).unwrap();
    let rows = &answer["results"][3]["rows"];
    assert_eq!((rows[0][4].clone(), rows[0][5]["width"].clone(), rows[0][5]["height"].clone()), (json!([0.0, 1.0, 5.0, 1.0]), json!(0.35), json!(2.4)));
    assert_eq!(answer["results"][4]["rows"][0][5], json!("HEB 200"));
    assert_eq!(app.modeller.model.standing_in(ElementId(1)).len(), 1, "the window went along with its wall");
    send(&mut app, json!([{ "id": "model.delete", "params": { "elements": "2..4" } }])).unwrap();
    assert_eq!(app.modeller.model.len(), 1);
    let sum = send(&mut app, json!([{ "id": "model.list" }])).unwrap();
    assert_eq!(sum["results"][0]["classes"], json!({ "IfcWall": 1 }));
}

#[test]
fn ducts_that_meet_are_joined_as_drawn_ones_are() {
    let mut app = ready();
    let answer = send(&mut app, json!([
        { "id": "model.add", "params": { "kind": "duct", "width": 0.3, "depth": 0.2, "at": [[0, 0], [6, 0], [6, 5]] } }
    ])).unwrap();
    assert_eq!(count(&app, "IfcDuctFitting"), 1);
    assert_eq!(answer["joins"], json!(3));
}

#[test]
fn a_bay_is_repeated_and_what_was_there_keeps_its_id() {
    let mut app = ready();
    send(&mut app, json!([{ "id": "model.add", "as": "c", "params": { "kind": "column", "at": [0, 0], "height": 3 } }, { "id": "model.copy", "params": { "elements": "$c", "by": [5, 0], "times": 99 } }])).unwrap();
    assert_eq!(app.modeller.model.len(), 100);
    let grid = app.modeller.model.grid;
    let Shape::Linear(last) = app.modeller.model.get(ElementId(100)).unwrap().shape_in_project(&grid) else { panic!() };
    assert!((last.start.x - 495.0).abs() < 1e-9);
}

// ---- the agents seen at work ----

fn ask(app: &mut App, cmd: &str, args: Value) -> Result<Value, String> {
    let (call, rx) = crate::remote::RemoteCall::new(cmd, args);
    let _ = app.update(Message::Remote(call));
    rx.try_recv().expect("answered at once")
}

/// A house of two storeys with grid lines, made with the crew on, as a window with remote control.
fn watched() -> App {
    let mut app = ready();
    app.remote.enabled = true;
    let made = send(&mut app, json!([
        { "id": "model.level", "params": { "levels": [{ "name": "First", "elevation": 3.0 }] } },
        { "id": "model.grid", "params": { "x": [0, 5, 10], "y": [0, 8] } },
        { "id": "model.add", "params": { "kind": "wall", "at": [[0, 0], [10, 0], [10, 8], [0, 8]], "closed": true, "width": 0.3 } },
        { "id": "model.add", "params": { "kind": "floor", "level": "First", "at": [0, 0, 10, 8] } },
    ]));
    made.expect("the house");
    app
}

fn hidden(app: &App) -> usize {
    app.units.iter().filter(|u| u[3] as u8 & crate::units::UNIT_HIDDEN != 0).count()
}

/// Plays until the crew is done; the stages it was on.
fn play(app: &mut App) -> Vec<&'static str> {
    let mut stages: Vec<&'static str> = Vec::new();
    for _ in 0..4000 {
        if !app.crew.busy() {
            break;
        }
        let _ = app.crew_step(1.0 / 30.0);
        let now = if app.active_doc_sheet.is_some() { "sheet" } else if app.shown_view().is_some() { "view" } else { "model" };
        if stages.last() != Some(&now) {
            stages.push(now);
        }
    }
    assert!(!app.crew.busy(), "it comes to an end");
    stages
}

#[test]
fn what_an_agent_makes_is_there_at_once_and_is_put_in_place_on_the_screen() {
    let mut app = watched();
    assert_eq!((count(&app, "IfcWall"), count(&app, "IfcSlab")), (4, 1), "the model does not wait");
    assert!(app.crew.busy() && hidden(&app) >= 5, "nothing is seen yet");
    assert!(app.crew.grid_shown(0) < 1.0);
    let _ = app.crew_step(0.0);
    assert!(app.crew_overlay().is_some());
    play(&mut app);
    assert_eq!(hidden(&app), 0);
    assert!(app.units.iter().all(|u| u[2] == 0.0), "everything stands where it belongs");
    assert!(app.crew_overlay().is_none() && app.crew.grid_shown(0) >= 1.0);
    // Escape puts it all there at once
    send(&mut app, json!([{ "id": "model.add", "params": { "kind": "wall", "at": [2, 0, 2, 8] } }])).unwrap();
    assert!(hidden(&app) > 0);
    let _ = app.update(Message::Escape);
    assert!(!app.crew.busy() && hidden(&app) == 0);
    // and with the agents off nothing is hidden
    ask(&mut app, "show", json!({ "on": false })).unwrap();
    send(&mut app, json!([{ "id": "model.add", "params": { "kind": "wall", "at": [3, 0, 3, 8] } }])).unwrap();
    assert!(!app.crew.busy() && hidden(&app) == 0);
}

#[test]
fn agents_draw_dimensions_and_lay_out_a_sheet_and_the_view_that_was_open_comes_back() {
    let mut app = watched();
    let _ = app.update(Message::Escape);
    ask(&mut app, "drawings", json!({ "action": "new_plan", "level": "First" })).unwrap();
    let plan = app.shown_view().expect("the plan shows").to_string();
    let answer = ask(&mut app, "drawings", json!({ "action": "dimension", "view": plan, "points": [[[0.0, -2.0], [5.0, -2.0], [10.0, -2.0]], [[12.0, 0.0], [12.0, 8.0]]], "agent": "Noor" })).unwrap();
    assert_eq!(answer["added"], 2);
    assert!(app.crew.agents.iter().any(|a| a.name == "Noor"));
    assert!(!app.crew.dimension_shown(&plan, 0), "it is still to be drawn");
    let wrong = ask(&mut app, "drawings", json!({ "action": "dimension", "view": plan, "points": [[[0.0, -3.0], [5.0, -3.0]], [[4.0, 4.0]]] }));
    assert!(wrong.unwrap_err().contains("dimension 2"));
    assert_eq!(app.document.view_marks(&plan).unwrap().0.len(), 2, "none of a refused list is kept");
    ask(&mut app, "drawings", json!({ "action": "new_sheet", "name": "Plans" })).unwrap();
    ask(&mut app, "drawings", json!({ "action": "place", "sheet": "Plans", "view": plan })).unwrap();
    ask(&mut app, "drawings", json!({ "action": "show_3d" })).unwrap();
    assert_eq!(play(&mut app), ["view", "sheet", "model"], "it goes along and comes back");
    // the dimensions are one step to take back
    let _ = app.update(Message::Undo);
}

#[test]
fn the_whole_project_is_built_once_more_and_a_picture_waits_for_it() {
    let mut app = watched();
    let _ = app.update(Message::Escape);
    let said = ask(&mut app, "show", json!({ "play": true, "agents": 6, "seconds": 9 })).unwrap();
    assert_eq!((said["playing"].as_bool(), said["agents"].as_array().map(Vec::len)), (Some(true), Some(6)));
    assert!(hidden(&app) >= 5);
    // a command finds things as it left them, and a picture waits
    let state = ask(&mut app, "get_state", json!({}));
    assert!(state.is_ok());
    let (call, rx) = crate::remote::RemoteCall::new("screenshot", json!({}));
    let _ = app.update(Message::Remote(call));
    assert!(rx.try_recv().is_err() && app.crew.waiting.len() == 1);
    play(&mut app);
    assert!(app.crew.waiting.is_empty() && app.remote.pending_shots.len() == 1);
    // a preview is a picture of the project alone
    let (call, _rx) = crate::remote::RemoteCall::new("preview", serde_json::Value::Null);
    assert_eq!((call.cmd.as_str(), &call.args["area"]), ("screenshot", &json!("viewport")));
    assert!(ask(&mut app, "show", json!({ "agents": 0 })).unwrap_err().contains("agents"));
    assert!(ask(&mut app, "show", json!({ "film": "x.avi" })).unwrap_err().contains(".mp4"));
    assert!(!app.crew.busy());
}
