//! What an edit costs in a large model, counted: it goes by what it touches and not by how much
//! there is. And what is kept through any series of edits is what a model built anew gives.

use super::*;
use crate::element::{LinearRole, OpeningKind, PointRole, Service, SlabRole, SystemDef};
use crate::void::VoidForm;
use crate::ProfileDef;

fn wall(start: DVec2, end: DVec2) -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
}

fn slab(lo: DVec2, hi: DVec2, top: f64) -> Shape {
    let outline = vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top, role: SlabRole::Floor, bulges: Vec::new(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None })
}

fn opening(kind: OpeningKind, at: DVec3, size: [f64; 3]) -> Shape {
    Shape::Point(PointDef { at, rotation: 0.0, size: size.into(), opening: Some(kind), mirrored: false, role: Default::default() })
}

fn line(start: DVec3, end: DVec3, size: f64, role: LinearRole) -> Shape {
    Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: size, height: size }, roll: 0.0, role })
}

/// The elements of a house, in the order they are made.
const HOUSE: usize = 15;
const PARTS: [&str; HOUSE] = ["south", "east", "north", "west", "floor", "door", "window", "beam", "beam on", "column", "duct", "duct on", "terminal", "shaft", "frame"];

fn part(house: usize, name: &str) -> ElementId {
    ElementId((house * HOUSE + PARTS.iter().position(|p| *p == name).unwrap() + 1) as u64)
}

/// `n` by `n` houses, 11 m apart: four walls on a floor with a shaft through it, a door and a
/// window in them, a frame of two beams and a column, two ducts to a terminal, a framed wall.
fn town(n: usize) -> Model {
    let mut m = Model::new(TileGrid::default());
    let grid = m.grid;
    let mut all = Vec::new();
    for k in 0..n * n {
        // (the first house has its neighbours beside it whatever the size of the town)
        let o = DVec2::new((k % n) as f64, (k / n) as f64) * 11.0;
        let at = |x: f64, y: f64| o + DVec2::new(x, y);
        let high = |x: f64, y: f64, z: f64| at(x, y).extend(z);
        let shapes = [
            wall(at(0.0, 0.0), at(8.0, 0.0)),
            wall(at(8.0, 0.0), at(8.0, 6.0)),
            wall(at(8.0, 6.0), at(0.0, 6.0)),
            wall(at(0.0, 6.0), at(0.0, 0.0)),
            slab(at(-0.1, -0.1), at(8.1, 6.1), 0.0),
            opening(OpeningKind::Door, high(2.0, 0.0, 0.0), [0.9, 0.04, 2.1]),
            opening(OpeningKind::Window, high(5.0, 0.0, 0.9), [1.2, 0.04, 1.2]),
            line(high(1.0, 2.0, 2.8), high(5.0, 2.0, 2.8), 0.2, LinearRole::Member),
            line(high(5.0, 2.0, 2.8), high(5.0, 5.0, 2.8), 0.2, LinearRole::Member),
            line(high(1.0, 2.0, 0.0), high(1.0, 2.0, 2.8), 0.15, LinearRole::Member),
            line(high(2.0, 4.0, 2.3), high(6.0, 4.0, 2.3), 0.2, LinearRole::Duct),
            line(high(6.0, 4.0, 2.3), high(6.0, 1.0, 2.3), 0.2, LinearRole::Duct),
            Shape::Point(PointDef { at: high(2.0, 4.0, 2.2), rotation: 0.0, size: DVec3::new(0.3, 0.3, 0.1), opening: None, mirrored: false, role: PointRole::AirTerminal }),
            opening(OpeningKind::Void, high(6.5, 4.5, -0.25), [0.5, 0.5, 0.25]),
            Shape::System(SystemDef { start: at(0.5, 5.0), end: at(3.5, 5.0), base: 0.0, height: 2.6, spacing: DVec2::new(0.6, 2.6), member: DVec2::new(0.05, 0.1), panel: 0.01, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, grid: None, pitch: 0.0 }),
        ];
        for (name, shape) in PARTS.into_iter().zip(shapes) {
            let mut e = Element::in_project(&grid, format!("{name} {k}"), None, shape);
            match name {
                "duct" | "duct on" | "terminal" => e.service = Some(Service::SupplyAir),
                "shaft" => e.void = Some(VoidForm { lying: true, ..Default::default() }),
                _ => {}
            }
            all.push(e);
        }
    }
    assert_eq!(m.add_all(all).unwrap().len(), n * n * HOUSE);
    m.update_joins("Joint", None);
    m.fit_voids();
    m
}

fn moved(m: &Model, id: ElementId, by: DVec3) -> Element {
    let mut e = m.get(id).unwrap().clone();
    e.translate(&m.grid, by);
    e
}

/// What the application does with an edit: puts it in, joins it, sees to the openings, finds what
/// it touched and evaluates that. How many elements were looked at and evaluated, and what was
/// touched.
fn cost(m: &mut Model, edit: impl FnOnce(&mut Model) -> Vec<ElementId>) -> (usize, usize, BTreeSet<ElementId>) {
    let before = m.clone();
    let (touched, looked, evaluated) = counted::during(|| {
        let changed = edit(m);
        m.update_joins("Joint", Some(&changed));
        m.fit_voids();
        let touched = m.touched_since(&before).unwrap();
        for id in &touched {
            let _ = m.evaluate(*id);
        }
        touched
    });
    (looked, evaluated, touched)
}

/// (The openings are fitted one by one: what is counted for them goes by how many there are.)
fn shafts(n: usize) -> usize {
    n * n
}

#[test]
fn an_edit_looks_at_what_it_touches_however_large_the_model_is() {
    type Edit = fn(&mut Model) -> Vec<ElementId>;
    fn go(m: &mut Model, name: &str, by: DVec3) -> Vec<ElementId> {
        let e = moved(m, part(0, name), by);
        m.edit_connected(vec![e], &[]).unwrap()
    }
    let edits: [(&str, Edit); 10] = [
        ("a wall is moved", |m| go(m, "south", DVec3::new(0.0, -0.4, 0.0))),
        ("a wall far from the others", |m| go(m, "west", DVec3::new(-3.0, 0.0, 0.0))),
        ("a door", |m| go(m, "door", DVec3::X * 0.3)),
        ("a floor", |m| go(m, "floor", DVec3::X * 0.5)),
        ("a beam with what it is joined to", |m| go(m, "beam on", DVec3::X * 0.5)),
        ("a duct with its bend", |m| go(m, "duct on", DVec3::X * 0.5)),
        ("a terminal with its duct", |m| go(m, "terminal", DVec3::Y * 0.1)),
        ("a framed wall", |m| go(m, "frame", DVec3::Y * 0.2)),
        ("a wall is taken out", |m| m.remove(part(0, "north")).iter().map(|e| e.id).collect()),
        ("a wall is added", |m| {
            let e = Element::in_project(&m.grid, m.free_name("Wall", 1), None, wall(DVec2::new(4.0, 0.0), DVec2::new(4.0, 6.0)));
            vec![m.add(e).unwrap()]
        }),
    ];
    let (mut small, mut large) = (town(4), town(16));
    assert!(large.len() > 3800 && large.len() > 15 * small.len());
    for (what, edit) in edits {
        let before = [small.clone(), large.clone()];
        let ((few, evaluated, touched), (many, as_many, _)) = (cost(&mut small, edit), cost(&mut large, edit));
        assert_eq!(evaluated, as_many, "{what}");
        // (each opening is looked at whether it still lies as it should: a look or some more)
        let voids = 8 * (shafts(16) - shafts(4));
        assert!(many <= few + voids, "{what}: {few} looked at in the small model, {many} in the large one");
        assert!(touched.len() < 30 && evaluated < 80, "{what}: {} touched, {evaluated} evaluated", touched.len());
        // taking it back and doing it again touch the same, and find it as cheaply
        for (now, was) in [(&before[1], &large), (&large, &before[1])] {
            let (again, looked, _) = counted::during(|| now.touched_since(was).unwrap());
            assert!(again.len() < 30, "{what}");
            assert!(looked < 1500, "{what}: {looked} looked at");
        }
    }
}

#[test]
fn the_fire_stops_a_run_passes_are_found_by_where_they_lie() {
    let stopped = |n: usize| {
        let mut m = town(n);
        for k in 0..n * n {
            let mut e = m.get(part(k, "shaft")).unwrap().clone();
            e.fire_stop = Some(Box::new(crate::fire_stop::FireStop { material: "mineral-wool".into(), ..Default::default() }));
            m.replace(e).unwrap();
        }
        m
    };
    // the duct ends beside the shaft of its house
    let edit = |m: &mut Model| {
        let e = moved(m, part(0, "duct on"), DVec3::X * 0.5);
        m.edit_connected(vec![e], &[]).unwrap()
    };
    let ((few, _, touched), (many, ..)) = (cost(&mut stopped(4), edit), cost(&mut stopped(16), edit));
    assert!(touched.contains(&part(0, "shaft")) && !touched.contains(&part(1, "shaft")), "{touched:?}");
    assert!(many <= few + 8 * (shafts(16) - shafts(4)), "{few} looked at in the small model, {many} in the large one");
}

#[test]
fn moving_a_hundred_walls_is_one_pass() {
    let mut of = Vec::new();
    for n in [8, 16] {
        let mut m = town(n);
        // twenty-five houses of the town, each with its four walls
        let ids: Vec<ElementId> = (0..5).flat_map(|y| (0..5).map(move |x| y * n + x)).flat_map(|house| ["south", "east", "north", "west"].map(|p| part(house, p))).collect();
        assert_eq!(ids.len(), 100);
        let (looked, evaluated, touched) = cost(&mut m, |m| {
            let all = ids.iter().map(|id| moved(m, *id, DVec3::new(0.0, 0.5, 0.0))).collect();
            m.edit_connected(all, &[]).unwrap()
        });
        assert!(ids.iter().all(|id| touched.contains(id)));
        assert!(evaluated <= 2 * touched.len() + 10, "{evaluated} evaluated for {} touched", touched.len());
        assert!(looked < 400 * touched.len(), "{looked} looked at");
        of.push((evaluated, touched.len()));
    }
    assert_eq!(of[0], of[1]);
}

#[test]
fn a_copy_shares_what_elements_are_found_by() {
    let m = town(8);
    let (copy, looked, _) = counted::during(|| {
        let copy = m.clone();
        assert_eq!(copy.connections_of(part(3, "beam")).count(), 2);
        copy
    });
    assert!(looked < 10, "{looked} looked at");
    assert!(copy == m && copy.differing(&m).is_empty());
}

/// Numbers without order, the same every time.
struct Dice(u64);

impl Dice {
    fn upto(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n
    }

    fn step(&mut self) -> f64 {
        (self.upto(9) as f64 - 4.0) * 0.25
    }
}

/// One edit out of a hat; the elements that changed, or none when it was refused.
fn any_edit(m: &mut Model, dice: &mut Dice) -> (&'static str, Vec<ElementId>) {
    let ids: Vec<ElementId> = m.iter().map(|e| e.id).collect();
    let solid: Vec<ElementId> = m.iter().filter(|e| !matches!(e.shape, Shape::Connection(_))).map(|e| e.id).collect();
    let any = |dice: &mut Dice, from: &[ElementId]| from[dice.upto(from.len())];
    let by = DVec3::new(dice.step(), dice.step(), 0.0);
    let place = DVec2::new(dice.upto(80) as f64, dice.upto(60) as f64) * 0.25;
    let new = |m: &mut Model, shape: Shape| {
        let e = Element::in_project(&m.grid, m.free_name("New", 1), None, shape);
        m.add(e).map(|id| vec![id]).unwrap_or_default()
    };
    let of = |m: &Model, wanted: fn(&Element) -> bool| m.iter().filter(|e| wanted(e)).map(|e| e.id).collect::<Vec<_>>();
    match dice.upto(15) {
        0..=2 => {
            let e = moved(m, any(dice, &solid), by);
            ("one moved", m.edit_connected(vec![e], &[]).unwrap_or_default())
        }
        3 => {
            let from = dice.upto(solid.len());
            let all = solid[from..].iter().take(8).map(|id| moved(m, *id, by)).collect();
            ("some moved", m.edit_connected(all, &[]).unwrap_or_default())
        }
        4 => {
            let mut e = m.get(any(dice, &solid)).unwrap().clone();
            match &mut e.shape {
                Shape::Planar(p) => p.thickness += 0.05,
                Shape::Linear(l) => l.end += by,
                Shape::Point(p) => p.size.x += 0.1,
                Shape::System(s) => s.end = s.start + (s.end - s.start).perp(),
                Shape::Connection(_) => {}
            }
            let id = e.id;
            ("one made another size", if m.replace(e).is_ok() { vec![id] } else { Vec::new() })
        }
        5 => ("a wall drawn", new(m, wall(place, place + if dice.upto(2) == 0 { DVec2::X } else { DVec2::Y } * 4.0))),
        6 => ("a beam drawn", new(m, line(place.extend(2.8), (place + DVec2::X * 4.0).extend(2.8), 0.2, LinearRole::Member))),
        7 => {
            let walls = of(m, |e| e.shape.is_wall());
            let Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) = m.get(any(dice, &walls)).unwrap().shape_in_project(&m.grid) else { unreachable!() };
            let turn = (end - start).to_angle();
            let mut shape = opening(OpeningKind::Window, start.lerp(end, 0.5).extend(base + 0.9), [0.6, 0.04, 1.0]);
            if let Shape::Point(p) = &mut shape {
                p.rotation = turn;
            }
            ("a window set", new(m, shape))
        }
        8 => ("a floor laid", new(m, slab(place, place + DVec2::new(5.0, 4.0), 3.0))),
        9 => {
            let gone = m.remove(any(dice, &ids));
            ("one taken out", gone.iter().map(|e| e.id).collect())
        }
        10 => {
            let from = dice.upto(solid.len());
            let some: Vec<ElementId> = solid[from..].iter().copied().take(4).collect();
            ("some taken out", m.remove_all(&some).iter().map(|e| e.id).collect())
        }
        11 => {
            let (wall, floor) = (any(dice, &of(m, |e| e.shape.is_wall())), any(dice, &of(m, |e| matches!(&e.shape, Shape::Planar(p) if matches!(p.form, PlanarForm::Slab { .. })))));
            let mut e = m.get(wall).unwrap().clone();
            if dice.upto(2) == 0 { e.under = Some(floor) } else { e.on = Some(floor) }
            ("a wall put up to a floor", if m.replace(e).is_ok() { vec![wall] } else { Vec::new() })
        }
        12 => {
            // a wall and the floor it stands on or two walls, joined along their line
            let planar = of(m, |e| matches!(e.shape, Shape::Planar(_)));
            let (a, b) = (any(dice, &planar), any(dice, &planar));
            let made = m.line_join_default(a, b).ok().filter(|_| a != b && !m.connections_of(a).any(|e| matches!(&e.shape, Shape::Connection(c) if c.joins(b)))).and_then(|c| {
                let e = Element::in_project(&m.grid, "Line", None, Shape::Connection(c));
                m.add(e).ok()
            });
            ("two joined along a line", made.map_or_else(Vec::new, |id| vec![id, a, b]))
        }
        13 => {
            let mut e = m.get(any(dice, &solid)).unwrap().clone();
            e.name = format!("{} again", e.name);
            let id = e.id;
            m.replace(e).unwrap();
            ("a name", vec![id])
        }
        _ => {
            let lines = of(m, |e| matches!(e.shape, Shape::Linear(_)));
            let e = moved(m, any(dice, &lines), DVec3::new(by.x, by.y, dice.step() * 0.4));
            ("a line moved", m.edit_connected(vec![e], &[]).unwrap_or_default())
        }
    }
}

#[test]
fn any_series_of_edits_leaves_what_a_model_built_anew_has() {
    for seed in 1..=4_u64 {
        let mut dice = Dice(seed * 7919);
        let mut m = town(2);
        let made = |m: &Model| m.iter().map(|e| (e.id, m.evaluate(e.id))).collect::<BTreeMap<_, _>>();
        let mut kept = made(&m);
        let mut steps = 0;
        for step in 0..60 {
            let before = m.clone();
            let (what, changed) = any_edit(&mut m, &mut dice);
            if changed.is_empty() {
                assert!(m == before, "seed {seed} step {step}: {what} was refused and left something");
                continue;
            }
            steps += 1;
            m.update_joins("Joint", Some(&changed));
            m.fit_voids();
            // the elements read into another model one by one, which finds everything itself
            let mut anew = Model::new(m.grid);
            m.iter().for_each(|e| anew.insert(e.clone()));
            assert!(m.index() == anew.index(), "seed {seed} step {step}: after {what} the elements are not found where they are");
            // what was touched made again, the rest as it was: all as made anew
            let touched = m.touched_since(&before).unwrap();
            for id in &touched {
                kept.insert(*id, m.evaluate(*id));
            }
            kept.retain(|id, _| m.get(*id).is_some());
            for (id, parts) in made(&anew) {
                assert!(kept.get(&id) == Some(&parts), "seed {seed} step {step}: after {what} of {changed:?}, {} {id:?} is not as made anew (touched: {})", m.get(id).unwrap().name, touched.contains(&id));
            }
            // and back again: the same elements the other way round
            assert!(before.touched_since(&m).unwrap().iter().all(|id| before.get(*id).is_some()));
        }
        assert!(steps > 40, "seed {seed}: only {steps} edits were taken");
    }
}
