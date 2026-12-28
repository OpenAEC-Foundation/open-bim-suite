//! What a change of a large model makes again: what it touches, once, however many elements it is
//! of and however many there are. And how long it takes, measured on request.

use super::modeller_lib::modelling;
use crate::app::{App, Message};
use bim_core::element::{OpeningKind, PlanarForm};
use bim_core::{CastIn, CastInKind, Element, ElementId, LinearDef, PlanarDef, PointDef, ProfileDef, Shape};
use glam::{DVec2, DVec3};
use std::collections::BTreeSet;
use std::sync::Arc;
use suite_modeller::explorer::*;
use suite_modeller::spaces::*;
use suite_modeller::transform::*;
use suite_modeller::*;

fn wall(a: DVec2, b: DVec2) -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
}

/// How many elements a house has: four walls, a door and a beam.
const HOUSE: u64 = 6;

/// `n` by `n` houses, 9 m apart; house `k` has the ids from `k * HOUSE + 1`, its walls first.
fn town(n: usize) -> App {
    let mut app = modelling();
    let level = app.document.levels()[0].path.clone();
    let grid = app.modeller.model.grid;
    let mut all = Vec::new();
    for k in 0..n * n {
        let at = |x: f64, y: f64| DVec2::new((k % n) as f64, (k / n) as f64) * 9.0 + DVec2::new(x, y);
        let shapes = [
            wall(at(0.0, 0.0), at(6.0, 0.0)),
            wall(at(6.0, 0.0), at(6.0, 5.0)),
            wall(at(6.0, 5.0), at(0.0, 5.0)),
            wall(at(0.0, 5.0), at(0.0, 0.0)),
            Shape::Point(PointDef { at: at(2.0, 0.0).extend(0.0), rotation: 0.0, size: DVec3::new(0.9, 0.04, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: Default::default() }),
            Shape::Linear(LinearDef { start: at(1.0, 2.5).extend(2.8), end: at(5.0, 2.5).extend(2.8), profile: ProfileDef::Rectangle { width: 0.2, height: 0.2 }, roll: 0.0, role: Default::default() }),
        ];
        all.extend(shapes.into_iter().enumerate().map(|(i, shape)| Element::in_project(&grid, format!("Part {}", k * HOUSE as usize + i + 1), Some(level.clone()), shape)));
    }
    app.modeller.model.add_all(all).unwrap();
    app.show_modelled();
    app.keep_model_history();
    app
}

fn part(house: usize, k: u64) -> ElementId {
    ElementId(house as u64 * HOUSE + k + 1)
}

/// What `work` made again of what is shown of the elements, how often the scene was put together
/// for it and how often the selection was followed.
fn done(app: &mut App, work: impl FnOnce(&mut App)) -> (BTreeSet<ElementId>, u64, usize) {
    let (before, scenes, selections) = (app.modeller.kept.shown.clone(), app.cut_epoch, suite_app::testing::selections());
    work(app);
    app.keep_model_history();
    let same = |id: &ElementId| match (before.get(id), app.modeller.kept.shown.get(id)) {
        (Some(Some(a)), Some(Some(b))) => Arc::ptr_eq(a, b),
        (Some(None), Some(None)) => true,
        _ => false,
    };
    let again = before.keys().chain(app.modeller.kept.shown.keys()).copied().filter(|id| !same(id)).collect();
    (again, app.cut_epoch - scenes, suite_app::testing::selections() - selections)
}

#[test]
fn one_wall_moved_in_a_large_model_makes_it_and_its_neighbours_again() {
    let mut app = town(10);
    let of_house: BTreeSet<ElementId> = (0..HOUSE).map(|k| part(44, k)).collect();
    let by = Map::Shift(DVec3::new(0.0, -0.5, 0.0));
    let mut selections = 0;
    let (again, scenes, _) = done(&mut app, |app| {
        app.transform_elements(&[part(44, 0)], &by, false);
        selections = app.selected_modelled().len();
    });
    assert!(again.contains(&part(44, 0)) && again.is_subset(&of_house), "{again:?}");
    assert_eq!((scenes, selections), (1, 1));
    // taken back and done again it is as much
    for message in [Message::Undo, Message::Redo] {
        let (back, _, _) = done(&mut app, |app| drop(app.update(message)));
        assert_eq!(back, again);
    }
    // a wall drawn, and one taken out
    let (new, _, _) = done(&mut app, |app| {
        app.add_element("Wall", None, wall(DVec2::new(-20.0, 0.0), DVec2::new(-20.0, 4.0))).unwrap();
    });
    assert_eq!(new.len(), 1);
    app.select_modelled(part(44, 1));
    let (gone, _, _) = done(&mut app, |app| drop(app.update(Message::DeletePicked)));
    assert!(gone.contains(&part(44, 1)) && gone.is_subset(&of_house), "{gone:?}");
}

#[test]
fn a_hundred_walls_are_moved_copied_mirrored_and_taken_out_in_one_go() {
    let mut app = town(10);
    let walls: Vec<ElementId> = (0..25).flat_map(|house| (0..4).map(move |k| part(house, k))).collect();
    let by = Map::Shift(DVec3::new(0.0, 0.5, 0.0));
    let one = done(&mut app, |app| drop(app.transform_elements(&walls[..1], &by, false)));
    let _ = app.update(Message::Undo);
    let before = app.modeller.model.clone();
    type Work<'a> = Box<dyn FnOnce(&mut App) + 'a>;
    let works: [(&str, Work<'_>); 4] = [
        ("moved", Box::new(|app: &mut App| drop(app.transform_elements(&walls, &by, false)))),
        ("mirrored", Box::new(|app: &mut App| drop(app.transform_elements(&walls, &Map::Flip { on: DVec2::X * -10.0, along: DVec2::Y }, false)))),
        ("copied", Box::new(|app: &mut App| {
            let made = app.transform_elements(&walls, &Map::Shift(DVec3::new(0.0, 200.0, 0.0)), true);
            let names: BTreeSet<&str> = app.modeller.model.iter().map(|e| e.name.as_str()).collect();
            assert_eq!((made.len(), names.len()), (100, app.modeller.model.len()), "each copy has a name of its own");
        })),
        ("taken out", Box::new(|app: &mut App| {
            app.select_modelled_all(&walls);
            drop(app.update(Message::DeletePicked));
        })),
    ];
    for (what, work) in works {
        let (again, scenes, selections) = done(&mut app, work);
        assert!(again.len() >= 100 && again.len() <= 25 * HOUSE as usize, "{what}: {}", again.len());
        assert_eq!(scenes, 1, "{what}: the scene is put together once");
        assert!(selections <= one.2 + 1, "{what}: the selection followed {selections} times, {} for one wall", one.2);
        // and it is one step to take back
        let _ = app.update(Message::Undo);
        assert!(app.modeller.model == before, "{what}");
    }
}

#[test]
fn what_is_cast_into_a_wall_goes_with_it_in_the_same_pass() {
    let mut app = modelling();
    let host = app.add_element("Wall", None, wall(DVec2::ZERO, DVec2::X * 4.0)).unwrap();
    let grid = app.modeller.model.grid;
    let at = DVec3::new(2.0, 0.1, 1.0);
    let mut item = Element::in_project(&grid, "Sleeve", None, Shape::Point(PointDef { at, rotation: 0.0, size: DVec3::splat(0.1), opening: None, mirrored: false, role: bim_core::PointRole::CastIn }));
    item.cast_in = Some(CastIn { kind: CastInKind::Sleeve, host, axis: -DVec3::Y, designation: String::new(), neck: None });
    let item = app.modeller.model.add(item).unwrap();
    app.show_modelled();
    app.keep_model_history();
    let (_, scenes, _) = done(&mut app, |app| drop(app.transform_elements(&[host], &Map::Shift(DVec3::Y), false)));
    let placed = |app: &App| app.modeller.model.get(item).unwrap().shape_in_project(&grid).placement().unwrap();
    assert!(placed(&app).distance(at + DVec3::Y) < 1e-9, "{}", placed(&app));
    assert_eq!(scenes, 1);
    assert_eq!(app.selected_modelled(), [host]);
    let _ = app.update(Message::Undo);
    assert!(placed(&app).distance(at) < 1e-9);
}

#[test]
fn the_spaces_kept_are_those_of_the_model_after_every_change() {
    let mut app = town(3);
    let anew = |app: &App| {
        let mut fresh = modelling();
        fresh.modeller.model = app.modeller.model.clone();
        fresh.spaces()
    };
    let shown = |app: &App| app.model.as_ref().unwrap().layers.shared().find(|l| l.name == SPACE_LAYER).cloned().unwrap();
    assert_eq!(app.spaces().len(), 9);
    let shift = |x: f64, y: f64| Map::Shift(DVec3::new(x, y, 0.0));
    type Work = fn(&mut App, &Map);
    let works: [(&str, Work, Map, usize); 5] = [
        ("a beam moved", |app, by| drop(app.transform_elements(&[part(4, 5)], by, false)), shift(0.3, 0.0), 9),
        ("a wall moved out of its house", |app, by| drop(app.transform_elements(&[part(4, 0)], by, false)), shift(0.0, -1.5), 8),
        ("moved back", |app, by| drop(app.transform_elements(&[part(4, 0)], by, false)), shift(0.0, 1.5), 9),
        ("a house moved", |app, by| drop(app.transform_elements(&[0, 1, 2, 3].map(|k| part(8, k)), by, false)), shift(2.0, 1.0), 9),
        ("a wall taken out", |app, _| {
            app.select_modelled(part(0, 1));
            drop(app.update(Message::DeletePicked));
        }, shift(0.0, 0.0), 8),
    ];
    for (what, work, by, count) in works {
        let before = shown(&app);
        work(&mut app, &by);
        assert_eq!(app.spaces(), anew(&app), "{what}");
        // their layer is made again when one of them is another, and only then
        let layer = space_layer(&app.spaces(), &app.sides_of_spaces(), &[(app.document.levels()[0].path.clone(), app.document.levels()[0].name.clone())]).unwrap();
        assert_eq!((&shown(&app).positions, &shown(&app).elements), (&layer.positions, &layer.elements), "{what}");
        assert_eq!(Arc::ptr_eq(&before, &shown(&app)), what == "a beam moved", "{what}");
        assert_eq!(app.spaces().len(), count, "{what}");
    }
    let _ = app.update(Message::Undo);
    assert_eq!(app.spaces(), anew(&app));
    assert_eq!(app.spaces().len(), 9);
    // a name given to one shows, though the walls are the same
    let before = shown(&app);
    app.name_space(2, "Kitchen");
    assert!(!Arc::ptr_eq(&before, &shown(&app)));
    let model = app.model.as_ref().unwrap();
    let named = model.layers.iter().filter(|l| l.name == SPACE_LAYER).flat_map(|l| &l.elements).filter(|e| model.element_props(e.0).iter().any(|(k, v)| k == "Name" && v == "Kitchen")).count();
    assert_eq!(named, 1);
}

#[test]
fn a_zone_and_its_piles_say_what_they_are_after_every_change() {
    use bim_core::pile::DrivingZone;
    let mut app = modelling();
    let grid = app.modeller.model.grid;
    let outline = |x: f64| [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)].map(|(u, v)| DVec2::new(x + u, v)).to_vec();
    let zones = ["A", "B"].map(|name| {
        let zone = DrivingZone::default().element(&grid, name, None, outline(if name == "A" { 0.0 } else { 10.0 }), 0.1);
        app.modeller.model.add(zone).unwrap()
    });
    let piles = [1.0, 2.0, 3.0].map(|x| {
        let shape = Shape::Linear(LinearDef { start: DVec3::new(x, 1.0, 0.0), end: DVec3::new(x, 1.0, -8.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.3 }, roll: 0.0, role: Default::default() });
        let mut e = Element::in_project(&grid, format!("Pile {x}"), None, shape);
        e.kind_data.pile_mut().number = Some(x as u64);
        app.modeller.model.add(e).unwrap()
    });
    app.show_modelled();
    let says = |app: &App, id: ElementId, key: &str| {
        let props = app.model.as_ref().unwrap().element_props(id.0);
        props.into_iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or_default()
    };
    // (what is shown after each is compared with the same made anew, see `show_modelled`)
    for (pile, zone) in [(0, 0), (1, 0), (2, 1), (0, 1)] {
        app.modeller.model.assign_to_zone(piles[pile], zones[zone], pile == 0).unwrap();
        app.show_modelled();
    }
    assert_eq!((says(&app, zones[0], "Piles"), says(&app, zones[1], "Piles")), ("1".into(), "2".into()));
    let mut named = app.modeller.model.get(zones[1]).unwrap().clone();
    named.name = "C".into();
    app.modeller.model.replace(named).unwrap();
    app.show_modelled();
    assert_eq!((says(&app, piles[0], "Driving zone"), says(&app, piles[1], "Driving zone")), ("C".into(), "A".into()));
    app.modeller.model.remove(piles[2]);
    app.show_modelled();
    assert_eq!(says(&app, zones[1], "Piles"), "1");
    app.modeller.model.remove(zones[1]);
    app.show_modelled();
    assert_eq!(says(&app, piles[1], "Driving zone"), "A");
}

/// Walls in one storey that close nothing in, as the table of `docs/performance/large-models.md`
/// is of, and a building of storeys of rooms. Run it alone and by name: from here on nothing kept
/// is compared with the same made anew.
#[test]
#[ignore = "a measurement; run it by name"]
fn how_long_an_edit_of_many_walls_takes() {
    suite_app::testing::measure();
    crate::frame_log::switch_on();
    let loose = [500, 2_000, 8_000, 17_500].map(|n| {
        let across = (n as f64).sqrt().ceil() as usize;
        let walls = (0..n).map(|k| {
            let at = DVec2::new((k % across) as f64 * 5.0, (k / across) as f64 * 5.0);
            (0, at, at + if k % 2 == 0 { DVec2::X } else { DVec2::Y } * 4.0)
        });
        (format!("{n} walls"), walls.collect::<Vec<_>>())
    });
    // storeys of 10 by 10 rooms, a wall for each side
    let storeys = [10, 80].map(|storeys| {
        let walls = (0..storeys).flat_map(|storey| (0..11).flat_map(move |i| (0..10).flat_map(move |k| {
            let (i, k) = (f64::from(i) * 4.0, f64::from(k) * 4.0);
            [(storey, DVec2::new(k, i), DVec2::new(k + 4.0, i)), (storey, DVec2::new(i, k), DVec2::new(i, k + 4.0))]
        })));
        let walls: Vec<_> = walls.collect();
        (format!("{} walls round {} rooms on {storeys} storeys", walls.len(), 100 * storeys), walls)
    });
    for (name, walls) in loose.into_iter().chain(storeys) {
        let n = walls.len();
        let mut app = modelling();
        let grid = app.modeller.model.grid;
        let level = app.document.levels()[0].path.clone();
        let walls: Vec<Element> = walls
            .into_iter()
            .enumerate()
            .map(|(k, (storey, a, b))| {
                let shape = Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: f64::from(storey) * 3.0, height: 2.8 }, thickness: 0.2, openings: Vec::new(), build_up: None });
                let on = if storey == 0 { level.clone() } else { format!("{level}-{storey}") };
                Element::in_project(&grid, format!("Wall {}", k + 1), Some(on), shape)
            })
            .collect();
        app.modeller.model.add_all(walls).unwrap();
        app.show_modelled();
        app.keep_model_history();
        let some: Vec<ElementId> = app.modeller.model.iter().map(|e| e.id).skip(n / 3).take(100).collect();
        let by = Map::Shift(DVec3::new(0.1, 0.0, 0.0));
        type Step<'a> = (&'a str, Box<dyn FnMut(&mut App) + 'a>);
        let steps: Vec<Step<'_>> = vec![
            ("move one", Box::new(|app: &mut App| drop(app.transform_elements(&some[..1], &by, false)))),
            ("take it back", Box::new(|app: &mut App| drop(app.update(Message::Undo)))),
            ("do it again", Box::new(|app: &mut App| drop(app.update(Message::Redo)))),
            ("add one", Box::new(|app: &mut App| { let _ = app.add_element("Wall", Some(level.clone()), wall(DVec2::new(-9.0, 0.0), DVec2::new(-9.0, 4.0))); })),
            ("move a hundred", Box::new(|app: &mut App| drop(app.transform_elements(&some, &by, false)))),
            ("the explorer's rows", Box::new(|app: &mut App| drop(app.explorer_rows(openaec_ui::Language::English)))),
            ("the spaces asked for", Box::new(|app: &mut App| drop(app.spaces()))),
        ];
        // each step five times, one after the other: the middle one of the times
        let mut times = vec![Vec::new(); steps.len()];
        let mut steps = steps;
        for _ in 0..5 {
            for ((_, step), times) in steps.iter_mut().zip(&mut times) {
                let start = std::time::Instant::now();
                step(&mut app);
                app.keep_model_history();
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        for ((what, _), mut times) in steps.into_iter().zip(times) {
            times.sort_by(f64::total_cmp);
            println!("{name}, {what}: {:.1} ms", times[2]);
        }
    }
}

/// What typing a value in the properties of one wall takes in a town of many: a character of it,
/// the value taken with Enter, and the same taken back; of a height and of the spacing of bars.
#[test]
#[ignore = "a measurement; run it by name"]
fn how_long_a_typed_value_takes_in_a_large_model() {
    use suite_modeller::element_props::*;
    suite_app::testing::measure();
    for n in [18, 54] {
        let mut app = town(n);
        let wall = part(n * n / 2, 0);
        let mut barred = app.modeller.model.get(wall).unwrap().clone();
        barred.nets = Some(Default::default());
        app.modeller.model.replace(barred).unwrap();
        app.show_modelled();
        app.keep_model_history();
        app.select_modelled(wall);
        let elements = app.modeller.model.len();
        for (what, field, values) in [("a height", ElementField::Height, ["2.75", "3.25"]), ("a bar spacing", ElementField::BottomSpacing, ["0.125", "0.175"])] {
            let mut times = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            let mut took = |which: usize, app: &mut App, message: Message| {
                let start = std::time::Instant::now();
                let _ = app.update(message);
                app.keep_model_history();
                times[which].push(start.elapsed().as_secs_f64() * 1000.0);
            };
            for round in 0..6 {
                let value = values[round % 2];
                for typed in 1..=value.len() {
                    took(0, &mut app, Message::ElementTyping(field, value[..typed].into()));
                }
                let before = app.modeller.model.clone();
                took(1, &mut app, Message::ElementFieldDone);
                assert!(app.modeller.model != before, "{what} {value} is taken");
                took(2, &mut app, Message::Undo);
                assert!(app.modeller.model == before, "{what}: one step");
                app.select_modelled(wall);
                // as it was before a value waited: used at every character
                took(3, &mut app, Message::ElementField(field, value.into()));
                let _ = app.update(Message::ElementFieldDone);
            }
            let [typing, taken, back, at_once] = times.map(|mut t| {
                t.sort_by(f64::total_cmp);
                t[t.len() / 2]
            });
            println!("{elements} elements, {what}: a character {typing:.2} ms, taken with Enter {taken:.1} ms, taken back {back:.1} ms, used at once {at_once:.1} ms");
        }
    }
}
