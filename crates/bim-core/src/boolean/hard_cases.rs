//! The booleans held against what must be true of any two bodies: what is taken out and what is
//! left are the whole, and two bodies together are both less what they share. Over bodies drawn
//! by chance, in the ways that are hard: on one grid, so that faces, edges and corners fall
//! together; a hair off it; skew; far from the origin; one cut after another. Before them the
//! smallest case of each fault this found.

use super::*;
use crate::chance::Chance;
use crate::mesh::Mesh;
use crate::profile::Profile;
use crate::solid::Axes;
use glam::DVec2;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn cuboid(lo: DVec3, hi: DVec3) -> Solid {
    let size = hi - lo;
    let axes = Axes::new(v((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z), DVec3::X, DVec3::Z).unwrap();
    Solid::extrude(&Profile::rectangle(size.x, size.y).unwrap(), &axes, size.z).unwrap()
}

/// The volume of `a` with `b` by `op`: nothing for what is empty, and the solid must show whole.
fn volume(a: &Solid, b: &Solid, op: BooleanOp) -> Result<f64, Refusal> {
    match boolean_whole(a, b, op) {
        Ok(s) => {
            s.check().unwrap();
            let shown = Mesh::of(&s).unwrap_or_else(|e| panic!("does not show: {e}")).area();
            assert!((shown - s.area()).abs() < 1e-5 * (1.0 + s.area()), "shows {shown} of {}", s.area());
            Ok(s.volume())
        }
        Err(Refusal::Empty) => Ok(0.0),
        Err(e) => Err(e),
    }
}

/// What is not right of `a` and `b` by the volumes.
fn wrong(a: &Solid, b: &Solid) -> Option<String> {
    let (va, vb) = (a.volume(), b.volume());
    let near = 1e-5 * (1.0 + va + vb);
    let [union, rest, both] = match [BooleanOp::Union, BooleanOp::Difference, BooleanOp::Intersection].map(|op| volume(a, b, op).map_err(|e| format!("{op:?}: {e}"))) {
        [Ok(u), Ok(d), Ok(i)] => [u, d, i],
        [Err(e), ..] | [_, Err(e), _] | [_, _, Err(e)] => return Some(e),
    };
    if (rest + both - va).abs() > near {
        return Some(format!("{rest} left and {both} shared of {va}"));
    }
    ((union + both - va - vb).abs() > near).then(|| format!("{union} together and {both} shared of {va} and {vb}"))
}

/// Holds `times` pairs of `made` against the volumes.
fn hold(times: u64, made: impl Fn(&mut Chance) -> [Solid; 2]) {
    let faults: Vec<String> = (0..times)
        .filter_map(|seed| {
            let [a, b] = made(&mut Chance::new(seed));
            wrong(&a, &b).map(|e| format!("{seed}: {e}"))
        })
        .collect();
    assert!(faults.is_empty(), "{} of {times}:\n{}", faults.len(), faults[..faults.len().min(12)].join("\n"));
}

/// A block on a grid of half metres.
fn block(c: &mut Chance) -> Solid {
    let lo = v(c.below(5) as f64, c.below(5) as f64, c.below(5) as f64) / 2.0;
    cuboid(lo, lo + v(1.0 + c.below(4) as f64, 1.0 + c.below(4) as f64, 1.0 + c.below(4) as f64) / 2.0)
}

/// A rectangle, a round, an I with thin webs, an L or a hollow section.
fn section(c: &mut Chance, size: f64) -> Profile {
    let i = |h: f64, b: f64, t: f64, f: f64| vec![[-b, -h], [b, -h], [b, f - h], [t, f - h], [t, h - f], [b, h - f], [b, h], [-b, h], [-b, h - f], [-t, h - f], [-t, f - h], [-b, f - h]];
    let square = |s: f64| vec![[-s, -s], [s, -s], [s, s], [-s, s]];
    let (outer, hole) = match c.below(5) {
        0 => (square(1.0).into_iter().map(|[x, y]| [x * c.between(0.3, 0.31), y * 0.7]).collect(), None),
        1 => {
            let (n, r) = (12 + c.below(20), c.between(0.05, 0.5));
            ((0..n).map(|k| (std::f64::consts::TAU * k as f64 / n as f64).sin_cos()).map(|(s, x)| [r * x, r * s]).collect(), None)
        }
        2 => (i(c.between(0.15, 0.5), c.between(0.1, 0.3), c.between(0.0025, 0.025), c.between(0.005, 0.05)), None),
        3 => (vec![[0.0, 0.0], [1.0, 0.0], [1.0, 0.4], [0.4, 0.4], [0.4, 1.0], [0.0, 1.0]], None),
        _ => (square(0.5), Some(square(0.4))),
    };
    let ring = |r: Vec<[f64; 2]>| r.into_iter().map(|[x, y]| DVec2::new(x, y) * size).collect::<Vec<_>>();
    Profile::new(ring(outer), hole.map(ring).into_iter().collect()).unwrap()
}

fn anywhere(c: &mut Chance) -> DVec3 {
    v(c.next() - 0.5, c.next() - 0.5, c.next() - 0.5)
}

/// Nothing, or a step of a hundred-millionth of a metre up to a centimetre.
fn hair(c: &mut Chance) -> f64 {
    if c.falls(0.3) { 0.0 } else { c.pick(&[-1.0, 1.0]) * 10f64.powf(c.between(-8.0, -2.0)) }
}

#[test]
fn two_blocks_corner_to_corner_are_one_body_of_two_lumps() {
    // the edge they touch in is there twice
    let a = cuboid(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0));
    let b = cuboid(v(1.0, 1.0, 0.0), v(2.0, 2.0, 1.0));
    let both = boolean(&a, &b, BooleanOp::Union).unwrap();
    assert!((both.volume() - 2.0).abs() < 1e-12);
    assert_eq!(both.positions.len(), 16, "each lump on its own points");
    // what is left when a block between them is taken out
    let row = cuboid(v(0.0, 0.0, 0.0), v(2.0, 2.0, 1.0));
    let corners = [cuboid(v(1.0, 0.0, 0.0), v(2.0, 1.0, 1.0)), cuboid(v(0.0, 1.0, 0.0), v(1.0, 2.0, 1.0))];
    assert!((difference(&row, &corners).unwrap().volume() - 2.0).abs() < 1e-12);
    // and it can be worked on further
    let hole = cuboid(v(0.5, 0.5, 0.2), v(1.5, 1.5, 0.8));
    assert_eq!(wrong(&both, &hole), None);
}

#[test]
fn an_edge_two_lumps_share_between_slabs_is_halved() {
    // both ends of the edge are one point of the slabs, so one of the two edges gets a point more
    let slabs = [cuboid(v(0.0, 0.0, -1.0), v(2.0, 2.0, 0.0)), cuboid(v(0.0, 0.0, 1.0), v(2.0, 2.0, 2.0))];
    let blocks = [cuboid(v(0.0, 0.0, 0.0), v(1.0, 1.0, 1.0)), cuboid(v(1.0, 1.0, 0.0), v(2.0, 2.0, 1.0))];
    let mut whole = slabs[0].clone();
    for b in [&blocks[0], &slabs[1], &blocks[1]] {
        whole = boolean_whole(&whole, b, BooleanOp::Union).unwrap();
    }
    assert!((whole.volume() - 10.0).abs() < 1e-12, "{}", whole.volume());
    assert_eq!(wrong(&whole, &cuboid(v(0.5, 0.5, 0.5), v(1.5, 1.5, 3.0))), None);
}

#[test]
fn a_hollow_starting_in_the_plane_of_a_face_round_it() {
    // a block standing in a hole of a slab: the slab's top has a hole there, or a notch, and the
    // cutter's first corner lies in the plane of that top, inside the block
    let block = cuboid(v(1.0, 1.0, 0.0), v(2.0, 2.0, 2.0));
    let tool = cuboid(v(1.2, 1.2, 1.0), v(1.4, 1.4, 1.5));
    for slab in [[3.0, 3.0], [2.0, 2.0], [2.0, 3.0], [3.0, 2.0]] {
        for turned in [false, true] {
            let slab = cuboid(DVec3::ZERO, v(slab[0], slab[1], 1.0));
            let (one, other) = if turned { (&block, &slab) } else { (&slab, &block) };
            let body = boolean_whole(one, other, BooleanOp::Union).unwrap();
            let hollow = boolean(&body, &tool, BooleanOp::Difference).unwrap();
            assert!((hollow.volume() - body.volume() + tool.volume()).abs() < 1e-9, "{} of {}", hollow.volume(), body.volume());
        }
    }
    // beside the block, over the slab: nothing is taken
    let slab = boolean_whole(&cuboid(DVec3::ZERO, v(3.0, 3.0, 1.0)), &block, BooleanOp::Union).unwrap();
    let above = cuboid(v(0.2, 0.2, 1.1), v(0.4, 0.4, 1.5));
    assert!((boolean(&slab, &above, BooleanOp::Difference).unwrap().volume() - slab.volume()).abs() < 1e-9);
}

#[test]
fn a_cutter_a_hair_out_of_line_with_the_faces_it_ends_in() {
    // an opening whose sides are the wall's own, the wall turned by less than can be seen
    let wall = cuboid(DVec3::ZERO, v(3.0, 0.3, 2.0));
    for turn in [1e-7, 6e-7, 1e-6, 2e-6, 3e-6, 1e-5, 1e-4] {
        for turn in [turn, -turn] {
            let axes = Axes::new(v(1.5, 0.15, 0.5), v(f64::cos(turn), f64::sin(turn), 0.0), DVec3::Z).unwrap();
            let tool = Solid::extrude(&Profile::rectangle(1.0, 0.3).unwrap(), &axes, 1.0).unwrap();
            assert_eq!(wrong(&wall, &tool), None, "{turn}");
        }
    }
}

#[test]
fn a_round_body_of_thousands_of_faces() {
    // the tree of a round body is as deep as it has faces
    let n = 3000;
    let ring = (0..n).map(|k| DVec2::from_angle(std::f64::consts::TAU * k as f64 / n as f64)).collect();
    let round = Solid::extrude(&Profile::new(ring, Vec::new()).unwrap(), &Axes::new(DVec3::ZERO, DVec3::X, DVec3::Z).unwrap(), 1.0).unwrap();
    let half = cuboid(v(-2.0, 0.0, -1.0), v(2.0, 2.0, 2.0));
    let cut = boolean(&round, &half, BooleanOp::Intersection).unwrap().volume();
    assert!((cut - round.volume() / 2.0).abs() < 1e-6, "{cut}");
}

#[test]
fn a_body_that_is_no_number_is_refused_not_worked_on() {
    let a = cuboid(DVec3::ZERO, DVec3::ONE);
    let mut b = cuboid(DVec3::ZERO, DVec3::ONE);
    b.positions[2].x = f64::NAN;
    for op in [BooleanOp::Union, BooleanOp::Difference, BooleanOp::Intersection] {
        assert_eq!(boolean(&a, &b, op), Err(Refusal::NotClosed));
        assert_eq!(boolean(&b, &a, op), Err(Refusal::NotClosed));
    }
    assert_eq!(difference(&a, &[a.translated(DVec3::X * 0.5), b]), Err(Refusal::NotClosed));
}

#[test]
fn blocks_on_a_grid_add_up() {
    hold(400, |c| [block(c), block(c)]);
}

#[test]
fn blocks_on_a_grid_turned_and_far_out_add_up() {
    hold(300, |c| {
        let turn = DVec2::from_angle(c.between(0.0, 6.3));
        let off = v(c.between(-900.0, 900.0), c.between(-900.0, 900.0), 0.1);
        [block(c), block(c)].map(|mut s| {
            for p in &mut s.positions {
                *p = turn.rotate(p.truncate()).extend(p.z) + off;
            }
            s
        })
    });
}

#[test]
fn bars_through_each_other_every_way_add_up() {
    hold(250, |c| {
        [(); 2].map(|()| {
            let axes = Axes::new(anywhere(c) * 0.8, anywhere(c), anywhere(c)).unwrap();
            Solid::extrude(&section(c, 1.0), &axes, c.between(0.5, 2.5)).unwrap()
        })
    });
}

#[test]
fn bars_along_the_axes_add_up() {
    hold(250, |c| {
        [(); 2].map(|()| {
            let k = c.below(3);
            let at = [DVec3::X, DVec3::Y, DVec3::Z];
            let place = (anywhere(c) * 20.0).round() / 20.0;
            Solid::extrude(&section(c, 1.0), &Axes::new(place, at[(k + 1) % 3], at[k]).unwrap(), c.below(20) as f64 / 10.0 + 0.1).unwrap()
        })
    });
}

#[test]
fn blocks_a_hair_off_the_grid_add_up() {
    hold(400, |c| {
        let off = |c: &mut Chance| c.pick(&[-1.0, 0.0, 1.0]) * 10f64.powf(c.between(-7.5, -4.5));
        let lo = v(c.below(3) as f64 / 2.0 + off(c), c.below(3) as f64 / 2.0 + off(c), c.below(3) as f64 / 2.0 + off(c));
        let hi = lo + v(0.5 + off(c), 0.5 + off(c), 0.5 + off(c));
        [cuboid(DVec3::ZERO, DVec3::ONE), cuboid(lo, hi)]
    });
}

#[test]
fn a_block_in_a_wall_turned_a_hair_adds_up() {
    hold(300, |c| {
        let turn = c.pick(&[-1.0, 1.0]) * 10f64.powf(c.between(-7.0, -2.0));
        let axes = Axes::new(v(c.between(1.0, 2.0), 0.15, 0.5), v(turn.cos(), turn.sin(), 0.0), DVec3::Z).unwrap();
        [cuboid(DVec3::ZERO, v(3.0, 0.3, 2.0)), Solid::extrude(&Profile::rectangle(1.0, 0.3).unwrap(), &axes, 1.0).unwrap()]
    });
}

/// Takes `cuts` bodies out one after another; at each the volumes must add up. How many cuts were
/// refused.
fn cut_on(body: Solid, cuts: usize, mut tool: impl FnMut() -> Solid) -> usize {
    let mut body = body;
    let mut refused = 0;
    for _ in 0..cuts {
        let tool = tool();
        let (Ok(rest), Ok(both)) = (volume(&body, &tool, BooleanOp::Difference), volume(&body, &tool, BooleanOp::Intersection)) else {
            refused += 1;
            continue;
        };
        assert!((rest + both - body.volume()).abs() < 1e-5 * (1.0 + body.volume()), "{rest} left and {both} shared of {}", body.volume());
        body = boolean(&body, &tool, BooleanOp::Difference).unwrap_or(body);
    }
    refused
}

#[test]
fn one_skew_cut_after_another_adds_up() {
    for seed in 0..150 {
        let c = &mut Chance::new(seed);
        let body = Solid::extrude(&section(c, 1.0), &Axes::new(anywhere(c), anywhere(c), anywhere(c)).unwrap(), c.between(1.0, 3.0)).unwrap();
        let refused = cut_on(body, 4, || Solid::extrude(&section(c, 0.4), &Axes::new(anywhere(c), anywhere(c), anywhere(c)).unwrap(), c.between(0.3, 2.3)).unwrap());
        assert_eq!(refused, 0, "{seed}");
    }
}

#[test]
fn cuts_that_graze_each_other_are_right_or_refused() {
    // the worst there is: block after block, each a hair out of line with the ones before
    let mut refused = 0;
    for seed in 0..200 {
        let c = &mut Chance::new(seed);
        let far = if c.falls(0.5) { DVec3::ZERO } else { v(c.between(0.0, 900.0), c.between(0.0, 900.0), 10.0) };
        let body = Solid::extrude(&section(c, 1.0), &Axes::new(far, DVec3::X, DVec3::Z).unwrap(), 2.0).unwrap();
        refused += cut_on(body, 4, || {
            let k = c.below(3);
            let at = [DVec3::X, DVec3::Y, DVec3::Z];
            let mut off = || v(hair(c), hair(c), hair(c));
            let (o, x, z) = (off(), at[(k + 1) % 3] + off(), at[k] + off());
            let place = v(c.below(5) as f64 - 2.0, c.below(5) as f64 - 2.0, c.below(5) as f64 + 3.0) / 5.0;
            Solid::extrude(&Profile::rectangle(0.4, 0.4).unwrap(), &Axes::new(far + place + o, x, z).unwrap(), 0.4 + hair(c).abs()).unwrap()
        });
    }
    assert!(refused <= 8, "{refused} of 800 refused");
}

#[test]
fn blocks_put_to_and_taken_from_each_other_on_a_grid_count_up() {
    // against a count of the cells of the grid that are full
    for seed in 0..100 {
        let c = &mut Chance::new(seed);
        let turn = DVec2::from_angle(if c.falls(0.5) { 0.0 } else { c.between(0.0, 6.0) });
        let off = v(c.between(0.0, 100.0), c.between(0.0, 900.0), 0.0);
        let place = |mut s: Solid| {
            for p in &mut s.positions {
                *p = turn.rotate(p.truncate()).extend(p.z) + off;
            }
            s
        };
        let cells: Vec<DVec3> = (0..8 * 4 * 4).map(|k| v((k % 8) as f64 + 0.5, (k / 8 % 4) as f64 + 0.5, (k / 32) as f64 + 0.5) / 4.0).collect();
        let mut full = vec![true; cells.len()];
        let mut body = place(cuboid(DVec3::ZERO, v(2.0, 1.0, 1.0)));
        for step in 0..6 {
            let lo = [8, 4, 4].map(|n| c.below(n));
            let hi = [0, 1, 2].map(|k| (lo[k] + 1 + c.below(2)).min([8, 4, 4][k]));
            let [lo, hi] = [lo, hi].map(|p| DVec3::from(p.map(|x| x as f64 / 4.0)));
            let put = c.falls(0.35);
            for (cell, full) in cells.iter().zip(&mut full) {
                if cell.cmpgt(lo).all() && cell.cmplt(hi).all() {
                    *full = put;
                }
            }
            let op = if put { BooleanOp::Union } else { BooleanOp::Difference };
            body = boolean(&body, &place(cuboid(lo, hi)), op).unwrap_or_else(|e| panic!("{seed}, step {step}, {op:?}: {e}"));
            let count = full.iter().filter(|f| **f).count() as f64 / 64.0;
            assert!((body.volume() - count).abs() < 1e-6, "{seed}, step {step}: {} for {count}", body.volume());
        }
    }
}
