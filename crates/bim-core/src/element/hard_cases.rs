//! Roofs, stairs, profiles and sizes that are hard to make: the smallest cases that went wrong
//! once, and shapes drawn by chance that must hold.

use super::*;
use crate::chance::Chance;

fn area(ring: &[DVec2]) -> f64 {
    (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn roof(ring: Vec<DVec2>, slope: Option<Slope>) -> PlanarDef {
    PlanarDef { form: PlanarForm::Slab { outline: ring, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: SlabRole::Roof, slope }, thickness: 0.2, openings: Vec::new(), build_up: None }
}

/// An outline that does not turn inwards: points round a circle, in order.
fn round(c: &mut Chance, size: f64) -> Vec<DVec2> {
    let n = 3 + c.below(6);
    let turns: Vec<f64> = (0..n).map(|_| c.between(0.3, 1.0)).collect();
    let whole: f64 = turns.iter().sum();
    let mut at = c.between(0.0, 6.0);
    turns
        .iter()
        .map(|t| {
            at += t / whole * std::f64::consts::TAU;
            DVec2::from_angle(at) * size
        })
        .collect()
}

#[test]
fn a_corner_on_a_straight_eave_does_not_give_its_plane_twice() {
    let pitch = 30f64.to_radians();
    // a rectangle with a corner halfway its south side, and one given twice
    let ring = [p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0), p(10.0, 6.0), p(10.0, 6.0), p(0.0, 6.0)];
    let planes = roof_planes(&ring, &[pitch; 6]).unwrap();
    assert_eq!(planes.len(), 4);
    assert!((planes.iter().map(|(r, _)| area(r)).sum::<f64>() - 60.0).abs() < 1e-9);
}

#[test]
fn the_planes_of_a_roof_cover_its_outline_once() {
    let mut c = Chance::new(11);
    for _ in 0..400 {
        let size = c.between(2.0, 20.0);
        let ring = round(&mut c, size);
        let mut angles: Vec<f64> = ring.iter().map(|_| if c.falls(0.25) { 0.0 } else { c.between(5.0, 70.0).to_radians() }).collect();
        angles[0] = 0.5;
        let planes = roof_planes(&ring, &angles).unwrap();
        let sum: f64 = planes.iter().map(|(r, _)| area(r)).sum();
        assert!((sum - area(&ring)).abs() < 1e-4 * area(&ring), "{sum} of {}: {ring:?} {angles:?}", area(&ring));
        for (r, slope) in &planes {
            // (a plane narrower than its cuts reach is not a body)
            if area(r) > 1e-2 {
                let solids = planar_solids(&roof(r.clone(), *slope)).unwrap_or_else(|e| panic!("{e:?}: {r:?} {slope:?}"));
                let want = area(r) / slope.unwrap().angle.cos() * 0.2;
                assert!((solids[0].volume() - want).abs() < 1e-6 * want.max(1.0) && solids[0].check().is_ok());
            }
        }
    }
}

#[test]
fn a_stair_in_an_outline_that_turns_inwards_has_its_treads_in_parts() {
    // a U whose legs both lie across the way it climbs: 3 long, legs 1 wide, 1 apart
    let outline = vec![p(0.0, 0.0), p(3.0, 0.0), p(3.0, 1.0), p(1.0, 1.0), p(1.0, 2.0), p(3.0, 2.0), p(3.0, 3.0), p(0.0, 3.0)];
    for ring in [outline.clone(), outline.iter().rev().copied().collect()] {
        let shape = StairShape::Outline { outline: ring, foot: p(0.0, 1.5), head: p(3.0, 1.5) };
        let treads = stair_treads(7, &shape).unwrap();
        // the first two over the whole width, the other four in two parts of 0.5 by 1
        assert_eq!(treads.iter().map(|t| t.1).collect::<Vec<_>>(), [1, 2, 3, 3, 4, 4, 5, 5, 6, 6]);
        assert!(treads[2..].iter().all(|t| (area(&t.0) - 0.5).abs() < 1e-6), "{treads:?}");
        assert!(stair_solids(0.1, 0.0, 2.8, 7, &shape).unwrap().iter().all(|s| s.check().is_ok()));
    }
}

#[test]
fn a_stair_of_any_shape_is_made_of_whole_treads_or_refused() {
    let mut c = Chance::new(12);
    let mut made = 0;
    for _ in 0..600 {
        let risers = c.below(20);
        let width = c.pick(&[0.0, 0.1, 0.8, 1.2, -1.0]);
        let shape = match c.below(3) {
            0 => {
                let mut at = p(0.0, 0.0);
                let path = (0..1 + c.below(4))
                    .map(|_| {
                        at += DVec2::from_angle(c.pick(&[0.0, 1.57, 0.8, -1.57, 3.1])) * c.pick(&[0.0, 1.0, 3.0]);
                        at
                    })
                    .collect();
                StairShape::Run { path, width, winders: c.below(4) }
            }
            1 => StairShape::Spiral { centre: p(1.0, 1.0), foot: p(1.0 + c.pick(&[0.0, 0.9, 1.3]), 1.0), width, turn: c.between(-8.0, 8.0) },
            _ => {
                let outline = round(&mut c, 2.0);
                StairShape::Outline { outline, foot: p(-1.5, 0.0), head: p(c.pick(&[-1.5, 1.5]), 0.3) }
            }
        };
        // (no panic, and what is made is whole)
        let sizes = stair_sizes(2.8, risers, &shape);
        assert_eq!(sizes.is_ok(), stair_treads(risers, &shape).is_ok());
        let _ = stair_railing(0.0, 2.8, risers, &shape);
        if let Ok(solids) = stair_solids(0.1, 0.0, 2.8, risers, &shape) {
            made += 1;
            assert!(!solids.is_empty() && solids.iter().all(|s| s.check().is_ok() && s.volume() > 0.0), "{shape:?}");
        }
    }
    assert!(made > 100, "{made}");
}

#[test]
fn a_member_with_a_web_of_a_tenth_of_a_millimetre_and_one_of_ten_kilometres_hold() {
    for (web, length) in [(1e-4, 6.0), (1e-5, 6.0), (0.007, 1e4), (1e-4, 1e4)] {
        let l = LinearDef { start: DVec3::new(100.0, 50.0, 3.0), end: DVec3::new(100.0 + length * 0.6, 50.0 + length * 0.8, 3.0), profile: ProfileDef::ISection { height: 0.3, width: 0.15, web, flange: 0.01 }, ..member() };
        let solid = linear_solid(&l, None, None).unwrap();
        let want = (2.0 * 0.15 * 0.01 + 0.28 * web) * length;
        assert!(solid.check().is_ok() && (solid.volume() - want).abs() < 1e-6 * want, "{web} {length}: {} {want}", solid.volume());
    }
}

fn member() -> LinearDef {
    serde_json::from_value(serde_json::json!({ "start": [0.0, 0.0, 0.0], "end": [1.0, 0.0, 0.0], "profile": { "kind": "rectangle", "width": 0.1, "height": 0.2 } })).expect("a member")
}

#[test]
fn a_slab_with_bowed_edges_and_holes_is_whole_or_refused() {
    let mut c = Chance::new(13);
    let mut made = 0;
    for _ in 0..400 {
        let mut outline = round(&mut c, 5.0);
        if c.falls(0.3) {
            outline.reverse();
        }
        let bulges: Vec<f64> = outline.iter().map(|_| c.pick(&[0.0, 0.0, 0.1, -0.2, 0.5, -1.0, 1.0, 5.0])).collect();
        // within it, at its edge, or outside
        let at = p(c.between(-6.0, 6.0), c.between(-6.0, 6.0));
        let holes = if c.falls(0.5) { vec![vec![at, at + p(1.0, 0.0), at + p(1.0, 1.0), at + p(0.0, 1.0)]] } else { Vec::new() };
        let slope = c.falls(0.4).then(|| Slope { edge: c.below(3), angle: c.between(-1.4, 1.4) });
        let slab = PlanarDef { form: PlanarForm::Slab { outline, holes, top: 3.0, bulges, role: SlabRole::Roof, slope }, thickness: 0.2, openings: Vec::new(), build_up: None };
        if let Ok(solids) = planar_solids(&slab) {
            made += 1;
            assert!(solids.iter().all(|s| s.check().is_ok() && s.volume() > 0.0), "{slab:?}");
        }
    }
    assert!(made > 100, "{made}");
}

#[test]
fn a_size_of_nothing_below_nothing_or_no_number_is_refused() {
    let mut model = crate::Model::new(TileGrid::default());
    let grid = model.grid;
    let bad = [0.0, -1.0, f64::NAN, f64::INFINITY];
    for size in bad {
        let wall = |end: f64, thickness: f64, height: f64| {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: p(0.0, 0.0), end: p(end, 0.0), base: 0.0, height }, thickness, openings: Vec::new(), build_up: None })
        };
        let slab = |x: f64, thickness: f64| Shape::Planar(PlanarDef { thickness, ..roof(vec![p(0.0, 0.0), p(x, 0.0), p(x, 1.0), p(0.0, 1.0)], None) });
        let point = |x: f64, z: f64| Shape::Point(PointDef { at: DVec3::ZERO, rotation: 0.0, size: DVec3::new(x, 1.0, z), opening: None, mirrored: false, role: PointRole::Object });
        let beam = |profile: ProfileDef| Shape::Linear(LinearDef { profile, ..member() });
        let mut shapes = vec![
            wall(1.0, size, 1.0),
            wall(1.0, 1.0, size),
            slab(1.0, size),
            point(size, 1.0),
            point(1.0, size),
            beam(ProfileDef::Rectangle { width: size, height: 0.1 }),
            beam(ProfileDef::Circle { diameter: size }),
            beam(ProfileDef::ISection { height: 0.3, width: 0.1, web: size, flange: 0.01 }),
        ];
        // (a length or a corner below nothing is the other way round)
        if size != -1.0 {
            shapes.push(wall(size, 1.0, 1.0));
            shapes.push(slab(size, 1.0));
        }
        for shape in shapes {
            let said = format!("{shape:?}");
            assert!(model.add(Element::in_project(&grid, "e", None, shape)).is_err(), "{said}");
        }
    }
    assert_eq!(model.iter().count(), 0);
}
