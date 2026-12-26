//! Walls meeting in every way that can be drawn: where they are joined, no two of them have room
//! in common, and none of what two of them shared before is left open between them. Over walls
//! drawn by chance, held in plan by points and as bodies by their volume; before them the
//! smallest case of each fault this found.

use super::*;
use crate::chance::Chance;
use crate::element::{BuildUpDef, LayerDef, Opening};
use crate::predicates::even_odd;
use crate::tile::TileGrid;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn wall(a: DVec2, b: DVec2, thickness: f64) -> Shape {
    Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: a, end: b, base: 0.0, height: 3.0 }, thickness, openings: Vec::new(), build_up: None })
}

fn model(walls: &[(DVec2, DVec2, f64)]) -> (Model, Vec<ElementId>) {
    let mut m = Model::new(TileGrid::default());
    let grid = m.grid;
    let ids = walls.iter().map(|&(a, b, t)| m.add(Element::in_project(&grid, "w", None, wall(a, b, t))).unwrap()).collect();
    (m, ids)
}

fn volume(m: &Model, id: ElementId) -> f64 {
    m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
}

fn common(m: &Model, a: ElementId, b: ElementId) -> f64 {
    let (pa, pb) = (m.evaluate(a).unwrap(), m.evaluate(b).unwrap());
    let shared = |x: &Solid, y: &Solid| match boolean(x, y, BooleanOp::Intersection) {
        Ok(s) => s.volume(),
        Err(Refusal::Empty) => 0.0,
        Err(e) => panic!("{e}"),
    };
    pa.iter().flat_map(|x| pb.iter().map(move |y| shared(&x.solid, &y.solid.translated(m.grid.offset(y.tile, x.tile))))).sum()
}

/// The room all walls take together: none counted twice.
fn together(m: &Model, ids: &[ElementId]) -> f64 {
    for (k, a) in ids.iter().enumerate() {
        for b in &ids[k + 1..] {
            let shared = common(m, *a, *b);
            assert!(shared < 1e-6, "{a:?} and {b:?} have {shared} in common");
        }
    }
    ids.iter().map(|id| volume(m, *id)).sum()
}

fn finish(m: &Model, id: ElementId) -> Vec<(ElementId, WallJointAt, WallFinish)> {
    m.wall_joints(id).iter().map(|j| (j.other, j.at, j.finish)).collect()
}

#[test]
fn two_walls_against_one_from_both_sides_each_stop_at_its_face() {
    // drawn to its axis, their ends meet there; neither may run into the other wall
    let (m, ids) = model(&[(p(0.0, 0.0), p(4.0, 0.0), 0.3), (p(2.0, 0.0), p(2.0, 2.0), 0.2), (p(2.0, -2.0), p(2.0, 0.0), 0.2)]);
    assert!((volume(&m, ids[0]) - 4.0 * 0.3 * 3.0).abs() < 1e-9);
    assert!((together(&m, &ids) - (4.0 * 0.3 + 2.0 * 1.85 * 0.2) * 3.0).abs() < 1e-9);
    for id in &ids[1..] {
        assert_eq!(finish(&m, *id).iter().map(|f| (f.0, f.2)).collect::<Vec<_>>(), [(ids[0], WallFinish::Stops)]);
    }
}

#[test]
fn two_walls_against_one_from_one_side_meet_each_other_and_stop_at_its_face() {
    // at 45 and 135 degrees from one point of its axis
    let (m, ids) = model(&[(p(-3.0, 0.0), p(3.0, 0.0), 0.2), (p(0.0, 0.0), p(2.0, 2.0), 0.2), (p(0.0, 0.0), p(-2.0, 2.0), 0.2)]);
    let all = together(&m, &ids);
    // over its length s and across it n the one to the right keeps what has y >= 0.1 and x >= 0:
    // s + n >= 0.1 sqrt 2 and s >= n
    let half = 0.1 / 2f64.sqrt();
    let gone = (0.1 + half) * 2.0 * half + (0.01 - half * half) / 2.0 + (0.01 - half * half) / 2.0;
    let one = volume(&m, ids[1]) / 3.0;
    assert!((one - (0.2 * 8f64.sqrt() - gone)).abs() < 1e-9, "{one}");
    assert!((volume(&m, ids[1]) - volume(&m, ids[2])).abs() < 1e-9);
    assert!((all - 3.0 * (6.0 * 0.2 + 2.0 * one)).abs() < 1e-9);
    assert!(finish(&m, ids[1]).iter().any(|f| f.0 == ids[0] && f.2 == WallFinish::Stops));
}

#[test]
fn walls_side_by_side_against_a_line_of_walls_share_no_room() {
    // the line steps from 0.4 to 0.2 thick at the point where two others stop against it
    let (m, ids) = model(&[(p(-3.0, 0.0), p(0.0, 0.0), 0.4), (p(0.0, 0.0), p(3.0, 0.0), 0.2), (p(0.0, 0.0), p(0.0, 3.0), 0.3), (p(0.0, 0.0), p(2.0, 2.0), 0.2)]);
    together(&m, &ids);
    // one alone, square on it: its end is stepped as the line is, so nothing stays open
    let (m, ids) = model(&[(p(-3.0, 0.0), p(0.0, 0.0), 0.4), (p(0.0, 0.0), p(3.0, 0.0), 0.2), (p(0.0, 0.0), p(0.0, 3.0), 0.3)]);
    let all = together(&m, &ids);
    assert!((all - 3.0 * (3.0 * 0.4 + 3.0 * 0.2 + 0.15 * (3.0 - 0.2) + 0.15 * (3.0 - 0.1))).abs() < 1e-9, "{all}");
}

#[test]
fn walls_at_one_point_of_unlike_thickness_nearly_straight_on() {
    // the faces of the first two cross metres away: they meet halfway between them
    let (m, ids) = model(&[(p(0.0, 0.0), p(4.0, 0.0), 0.4), (p(0.0, 0.0), p(-4.0, -0.2), 0.1), (p(0.0, 0.0), p(0.3, 4.0), 0.2)]);
    let all = together(&m, &ids);
    assert!(all > 3.0 * (1.6 + 0.4 + 0.8) * 0.93, "{all}");
    assert!(ids.iter().all(|id| finish(&m, *id).iter().all(|f| f.2 == WallFinish::Mitre)));
}

#[test]
fn ends_drawn_a_hair_apart_are_one_corner() {
    // 1.5 mm apart: more than the join tolerance, and one just past the other
    for off in [p(0.0, 0.0), p(0.0009, 0.0), p(0.0015, 0.001), p(-0.0015, 0.001), p(0.0015, -0.001), p(0.006, 0.004)] {
        let (m, ids) = model(&[(p(0.0, 0.0), p(4.0, 0.0), 0.3), (off, p(1.5, 3.5) + off, 0.2)]);
        together(&m, &ids);
        assert!(finish(&m, ids[0]).iter().any(|f| f.2 == WallFinish::Mitre), "{off}");
    }
}

#[test]
fn a_wall_shorter_than_its_corners_is_what_they_leave_of_it() {
    // a splay of 0.25 between two walls 0.4 thick: on the inside there is nothing of it left
    let (m, ids) = model(&[(p(-3.0, 0.0), p(0.0, 0.0), 0.4), (p(0.0, 0.0), p(0.05, 0.05), 0.4), (p(0.05, 0.05), p(0.05, 3.0), 0.4)]);
    let joints = finish(&m, ids[1]);
    let told = joints.iter().any(|f| f.2 == WallFinish::Unjoined);
    let shared: f64 = common(&m, ids[0], ids[1]) + common(&m, ids[1], ids[2]);
    assert!(told || shared < 1e-6, "{shared} in common and not told: {joints:?}");
    // a splay it is only just long enough for
    let (m, ids) = model(&[(p(-3.0, 0.0), p(0.0, 0.0), 0.4), (p(0.0, 0.0), p(0.12, 0.12), 0.4), (p(0.12, 0.12), p(0.12, 3.0), 0.4)]);
    assert!(finish(&m, ids[1]).iter().all(|f| f.2 == WallFinish::Mitre));
    together(&m, &ids);
}

#[test]
fn a_layer_no_corner_leaves_anything_of_goes_and_the_others_stay_joined() {
    // a splay between two corners, whose cuts cross within the wall: of its inner layer, 25 mm on
    // the inside, nothing is left
    let mut m = Model::new(TileGrid::default());
    let grid = m.grid;
    let layers = |a: DVec2, b: DVec2| {
        let Shape::Planar(mut w) = wall(a, b, 0.4) else { unreachable!() };
        w.build_up = Some(BuildUpDef { id: "t".into(), layers: [0.1, 0.275, 0.025].map(layer).to_vec() });
        Shape::Planar(w)
    };
    let points = [p(-3.0, 0.0), p(0.0, 0.0), p(0.1, 0.1), p(0.1, 3.0)];
    let ids: Vec<ElementId> = points.windows(2).map(|w| m.add(Element::in_project(&grid, "w", None, layers(w[0], w[1]))).unwrap()).collect();
    assert!(finish(&m, ids[1]).iter().all(|f| f.2 == WallFinish::Mitre));
    assert_eq!(m.evaluate(ids[1]).unwrap().len(), 2);
    // its corners with the two are made, and it is what they leave: 0.1 sqrt 2 on its axis, less
    // tan 22.5 degrees either end for each step inwards, down to nothing
    assert!(common(&m, ids[0], ids[1]) < 1e-6 && common(&m, ids[1], ids[2]) < 1e-6);
    let slope = 2.0 * (std::f64::consts::PI / 8.0).tan();
    let outer = 0.1 * 2f64.sqrt() + 0.2 * slope;
    assert!((volume(&m, ids[1]) - 3.0 * outer * outer / slope / 2.0).abs() < 1e-9, "{}", volume(&m, ids[1]));
}

fn layer(thickness: f64) -> LayerDef {
    LayerDef { material: "concrete".into(), thickness, cavity: false }
}

#[test]
fn an_opening_at_a_joint_or_over_it_leaves_the_corner_closed() {
    let opening = |along: f64| Opening { along, sill: 0.0, width: 0.9, height: 2.1, framing: None };
    for along in [-0.4, -0.1, 0.0, 0.05, 0.1, 0.5, 3.0, 3.1, 3.4] {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let Shape::Planar(mut w) = wall(p(0.0, 0.0), p(4.0, 0.0), 0.2) else { unreachable!() };
        w.openings.push(opening(along));
        let a = m.add(Element::in_project(&grid, "w", None, Shape::Planar(w))).unwrap();
        let b = m.add(Element::in_project(&grid, "w", None, wall(p(0.0, 0.0), p(0.0, 3.0), 0.2))).unwrap();
        let c = m.add(Element::in_project(&grid, "w", None, wall(p(4.0, 0.0), p(4.5, 3.0), 0.3))).unwrap();
        together(&m, &[a, b, c]);
        // over the opening the corner is there as without one
        let (whole, ids) = model(&[(p(0.0, 0.0), p(4.0, 0.0), 0.2), (p(0.0, 0.0), p(0.0, 3.0), 0.2), (p(4.0, 0.0), p(4.5, 3.0), 0.3)]);
        let taken = volume(&whole, ids[0]) - volume(&m, a);
        assert!(taken > 0.0 && taken < 0.9 * 2.1 * 0.2 + 1e-6, "{along}: {taken}");
    }
}

/// The footprint of wall `id` at mid height as it is joined, and those taken out of it, in project
/// coordinates (a wall is joined in the frame of its own tile, and they may lie in several); none
/// where a joint of it is told as not made.
fn plan(m: &Model, id: ElementId) -> Option<(Vec<DVec2>, Vec<[DVec2; 4]>)> {
    let e = m.get(id).unwrap();
    let me = wall_of(m, e, e.tile).unwrap();
    let l = me.left() * me.half;
    let origin = m.grid.origin(e.tile).truncate();
    let placed = |ring: Vec<DVec2>| ring.into_iter().map(|q| q + origin).collect::<Vec<_>>();
    let whole = vec![me.start - l, me.start + l, me.end + l, me.end - l];
    let Some(join) = wall_join(m, e) else { return Some((placed(whole), Vec::new())) };
    if join.joints.iter().any(|j| j.finish == WallFinish::Unjoined) {
        return None;
    }
    let ring = join.bands.first().map_or(whole, |b| b.footprint.clone());
    Some((placed(ring), join.slots.iter().map(|s| s.footprint.map(|q| q + origin)).collect()))
}

/// Holds `times` plans of `made` against points drawn near the walls: none in two walls, and few
/// in none of them that lay in two before. Plans with a joint told as not made are passed over;
/// at least `share` of them must be left.
fn hold(times: u64, share: f64, made: impl Fn(&mut Chance) -> Vec<(DVec2, DVec2, f64)>) {
    let (mut faults, mut held) = (Vec::new(), 0);
    for seed in 0..times {
        let c = &mut Chance::new(seed);
        // each drawn either way
        let walls: Vec<_> = made(c).into_iter().map(|(a, b, t)| if c.falls(0.5) { (a, b, t) } else { (b, a, t) }).collect();
        let (m, ids) = model(&walls);
        let Some(plans) = ids.iter().map(|id| plan(&m, *id)).collect::<Option<Vec<_>>>() else { continue };
        held += 1;
        let before = |q: DVec2| walls.iter().filter(|(a, b, t)| {
            let d = (*b - *a).normalize();
            (q - *a).dot(d) >= 0.0 && (q - *b).dot(d) <= 0.0 && (q - *a).perp_dot(d).abs() <= t / 2.0
        }).count();
        let (mut twice, mut open) = (0, 0);
        for _ in 0..300 {
            let (a, b, t) = c.pick(&walls);
            let (d, length) = ((b - a).normalize(), a.distance(b));
            let along = match c.below(3) {
                0 => c.between(-0.3, 0.6),
                1 => length - c.between(-0.3, 0.6),
                _ => c.between(0.0, length),
            };
            let q = a + d * along + d.perp() * c.between(-0.65, 0.65) * t;
            let now = plans.iter().filter(|(ring, slots)| even_odd(ring, q) && !slots.iter().any(|s| even_odd(s, q))).count();
            twice += usize::from(now > 1);
            open += usize::from(now == 0 && before(q) > 1);
        }
        if twice > 0 || open > 15 {
            faults.push(format!("{seed}: {twice} in two, {open} in none, {walls:?}"));
        }
    }
    assert!(faults.is_empty(), "{} of {held}:\n{}", faults.len(), faults[..faults.len().min(8)].join("\n"));
    assert!(held as f64 >= share * times as f64, "{held} of {times} joined");
}

const THICK: [f64; 6] = [0.07, 0.1, 0.15, 0.2, 0.3, 0.4];

fn ray(turn: f64, length: f64) -> DVec2 {
    DVec2::from_angle(turn) * length
}

/// Directions at least `apart` from each other, half the times of whole steps of 15 degrees.
fn directions(c: &mut Chance, n: usize, apart: f64) -> Vec<f64> {
    use std::f64::consts::{PI, TAU};
    let mut made: Vec<f64> = Vec::new();
    let steps = c.falls(0.5);
    while made.len() < n {
        let turn = if steps { c.below(24) as f64 * PI / 12.0 } else { c.between(0.0, TAU) };
        let near = |t: &f64| {
            let d = (t - turn).rem_euclid(TAU);
            d.min(TAU - d) < apart
        };
        if !made.iter().any(near) {
            made.push(turn);
        }
    }
    made
}

#[test]
fn two_walls_at_a_corner() {
    hold(400, 0.95, |c| {
        let one = c.falls(0.5).then(|| c.pick(&THICK));
        let turned = directions(c, 2, 0.35);
        turned.into_iter().map(|t| (DVec2::ZERO, ray(t, c.between(1.5, 5.0)), one.unwrap_or_else(|| c.pick(&THICK)))).collect()
    });
}

#[test]
fn two_walls_at_a_corner_drawn_loosely() {
    hold(300, 0.95, |c| {
        let off = p(c.between(-0.001, 0.001), c.between(-0.001, 0.001));
        let turned = directions(c, 2, 0.35);
        vec![(DVec2::ZERO, ray(turned[0], 3.0), c.pick(&THICK)), (off, ray(turned[1], c.between(1.5, 5.0)), c.pick(&THICK))]
    });
}

#[test]
fn a_wall_on_another_and_across_it() {
    hold(300, 0.99, |c| {
        let at = p(c.between(1.0, 3.0), 0.0);
        let turn = c.between(0.4, 2.7);
        let from = if c.falls(0.5) { at + p(0.0, c.between(-0.03, 0.03)) } else { at - ray(turn, c.between(1.0, 2.0)) };
        vec![(DVec2::ZERO, p(4.0, 0.0), c.pick(&THICK)), (from, at + ray(turn, c.between(1.0, 4.0)), c.pick(&THICK))]
    });
}

#[test]
fn three_and_four_walls_at_one_point() {
    for n in [3, 4] {
        hold(400, 0.9, |c| {
            let one = c.falls(0.5).then(|| c.pick(&THICK));
            let turned = directions(c, n, 0.45);
            turned.into_iter().map(|t| (DVec2::ZERO, ray(t, c.between(2.0, 4.0)), one.unwrap_or_else(|| c.pick(&THICK)))).collect()
        });
    }
}

#[test]
fn several_walls_ending_at_one_place_on_another() {
    hold(400, 0.9, |c| {
        let at = p(c.between(1.0, 3.0), 0.0);
        let n = 2 + c.below(2);
        let turned: Vec<f64> = loop {
            let t = directions(c, n, 0.45);
            // none along the wall itself
            if t.iter().all(|t| t.sin().abs() > 0.35) {
                break t;
            }
        };
        std::iter::once((DVec2::ZERO, p(4.0, 0.0), c.pick(&THICK))).chain(turned.into_iter().map(|t| (at, at + ray(t, c.between(2.0, 4.0)), c.pick(&THICK)))).collect()
    });
}

#[test]
fn walls_round_a_room_along_their_faces_or_their_axes() {
    hold(200, 0.9, |c| {
        let (w, d) = (c.between(1.0, 5.0), c.between(1.0, 4.0));
        if c.falls(0.5) {
            // slanting a little, corner to corner
            let corners = [p(0.0, 0.0), p(w, 0.0), p(w + c.between(-0.4, 0.4), d), p(c.between(-0.4, 0.4), d + c.between(-0.4, 0.4))];
            return (0..4).map(|k| (corners[k], corners[(k + 1) % 4], c.pick(&THICK))).collect();
        }
        let t = [(); 4].map(|()| c.pick(&THICK));
        vec![
            (p(0.0, t[0] / 2.0), p(w, t[0] / 2.0), t[0]),
            (p(w - t[1] / 2.0, 0.0), p(w - t[1] / 2.0, d), t[1]),
            (p(w, d - t[2] / 2.0), p(0.0, d - t[2] / 2.0), t[2]),
            (p(t[3] / 2.0, d), p(t[3] / 2.0, 0.0), t[3]),
        ]
    });
}

#[test]
fn joined_walls_of_layers_and_heights_are_bodies_with_no_room_in_common() {
    // fewer, and as bodies: layers, other heights, an opening, far from the origin
    for seed in 0..60 {
        let c = &mut Chance::new(seed);
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let off = if c.falls(0.5) { DVec2::ZERO } else { p(c.between(-5e4, 5e4), c.between(-5e4, 5e4)) };
        let n = 2 + c.below(3);
        let turned = directions(c, n, 0.6);
        let ids: Vec<ElementId> = turned
            .into_iter()
            .map(|t| {
                let Shape::Planar(mut w) = wall(off, off + ray(t, c.between(3.0, 5.0)), c.pick(&THICK)) else { unreachable!() };
                if let PlanarForm::Wall { base, height, .. } = &mut w.form {
                    (*base, *height) = (c.pick(&[0.0, 0.0, 0.5, 1.0]), c.pick(&[2.0, 3.0, 3.0]));
                }
                if c.falls(0.5) {
                    let layers = (0..1 + c.below(3)).map(|_| layer(c.pick(&[0.0125, 0.05, 0.1, 0.15]))).collect();
                    w.build_up = Some(BuildUpDef { id: "t".into(), layers });
                }
                if c.falls(0.3) {
                    w.openings.push(Opening { along: c.between(0.05, 2.0), sill: c.pick(&[0.0, 0.8]), width: 0.9, height: 1.1, framing: None });
                }
                m.add(Element::in_project(&grid, "w", None, Shape::Planar(w))).unwrap()
            })
            .collect();
        for (k, a) in ids.iter().enumerate() {
            let e = m.get(*a).unwrap();
            // the join is made, not passed over: the body is what its bands say
            if let Some(join) = wall_join(&m, e).filter(|j| !j.bands.is_empty()) {
                assert!(join.prism().is_ok(), "{seed}");
            }
            for b in &ids[k + 1..] {
                let told = m.wall_joints(*a).iter().any(|j| j.finish == WallFinish::Unjoined);
                let shared = common(&m, *a, *b);
                assert!(told || shared < 1e-6, "{seed}: {shared}");
            }
        }
    }
}
