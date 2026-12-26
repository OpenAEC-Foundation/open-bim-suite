use super::*;

#[test]
fn an_extra_says_what_it_is_for_and_an_older_file_reads_as_the_usual() {
    let mut starters: Extra = serde_json::from_value(serde_json::json!({"kind": "starters", "diameter": 0.008, "spacing": 0.1, "up": 0.9, "into": 0.8, "left": true})).unwrap();
    assert_eq!(starters.sort(), BarSort::Starters);
    starters.set_sort(BarSort::StarterNet);
    let written = serde_json::to_value(starters).unwrap();
    assert_eq!(written["sort"], "starter-net");
    assert_eq!(serde_json::from_value::<Extra>(written).unwrap(), starters);
    // the usual again: nothing is written
    starters.set_sort(BarSort::Starters);
    assert!(serde_json::to_value(starters).unwrap().get("sort").is_none());
    assert!(BarSort::ALL.into_iter().all(|sort| BarSort::from_key(sort.key()) == Some(sort)));
}

#[test]
fn a_column_has_bars_up_its_sides_between_its_corners() {
    // 400 × 400: 3Ø20 at two sides and one more up each of the others: 8 all round
    let section = Profile::rectangle(0.4, 0.4).unwrap();
    let bars = |count| Bars { count, diameter: 0.02 };
    let cage = Reinforcement { top: bars(3), bottom: bars(3), side: bars(1), ..Default::default() };
    let rows = cage.bars(&section, 4.0).unwrap();
    assert_eq!(rows.iter().map(|r| (r.kind, r.count)).collect::<Vec<_>>()[..3], [(BarKind::Top, 3), (BarKind::Bottom, 3), (BarKind::Side, 2)]);
    let centres = cage.centres(&section).unwrap();
    // half way up, against the stirrup: 200 less 30 cover, 8 of stirrup and half a bar
    for x in [-0.152, 0.152] {
        assert!(centres.iter().any(|(c, _)| (c.x - x).abs() < 1e-9 && c.y.abs() < 1e-9), "{centres:?}");
    }
    assert_eq!(centres.len(), 8);
    // more than have room above each other are refused, and none is written to the file
    assert_eq!(Reinforcement { side: bars(9), ..cage }.bars(&section, 4.0), Err(Refusal::BarsDoNotFit));
    assert!(serde_json::to_value(Reinforcement::default()).unwrap().get("side").is_none());
}

#[test]
fn a_round_column_has_its_bars_in_a_circle_inside_round_stirrups() {
    let section = Profile::circle(0.42).unwrap();
    let cage = Reinforcement { bottom: Bars { count: 8, diameter: 0.02 }, ..Default::default() };
    let rows = cage.bars(&section, 4.0).unwrap();
    assert_eq!(rows.iter().map(|r| (r.kind, r.count)).collect::<Vec<_>>(), [(BarKind::Bottom, 8), (BarKind::Stirrup, 27)]);
    // the hoop on its centre line: 420 less twice 34
    assert!(matches!(rows[1].shape, BarShape::Hoop(d) if (d - 0.352).abs() < 1e-3), "{:?}", rows[1].shape);
    let centres = cage.centres(&section).unwrap();
    assert!(centres.len() == 8 && centres.iter().all(|(c, _)| (c.length() - 0.162).abs() < 1e-3), "{centres:?}");
    let member = crate::element::LinearDef { start: glam::DVec3::ZERO, end: glam::DVec3::Z * 4.0, profile: crate::ProfileDef::Circle { diameter: 0.42 }, roll: 0.0, role: Default::default() };
    let solids = cage.solids(&member, &[]).unwrap();
    assert_eq!(solids.len(), 35);
    // all of it stays the cover inside the concrete
    for (_, solid) in &solids {
        for p in crate::Mesh::of(solid).unwrap().positions {
            assert!(p.truncate().length() < 0.18 + 1e-3 && p.z > 0.025 && p.z < 3.975, "{p}");
        }
    }
    // too few to be a cage, and too many beside each other
    for count in [4, 40] {
        assert_eq!(Reinforcement { bottom: Bars { count, diameter: 0.02 }, ..cage }.bars(&section, 4.0), Err(Refusal::BarsDoNotFit));
    }
}

#[test]
fn a_beam_lists_its_bars_with_lengths_and_weights() {
    // 300 × 500, 6 m long
    let section = Profile::rectangle(0.3, 0.5).unwrap();
    let rows = Reinforcement::default().bars(&section, 6.0).unwrap();
    assert_eq!(rows.iter().map(|r| (r.kind, r.count)).collect::<Vec<_>>(), [(BarKind::Top, 2), (BarKind::Bottom, 3), (BarKind::Stirrup, 40)]);
    // straight bars: the length less the cover at both ends
    assert!((rows[0].length - 5.94).abs() < 1e-12 && (rows[1].length - 5.94).abs() < 1e-12);
    // a stirrup: 2 × (232 + 432) on its centre line and two hooks of 80
    assert!((rows[2].length - (2.0 * (0.232 + 0.432) + 0.16)).abs() < 1e-12, "{}", rows[2].length);
    // Ø16 weighs 1.578 kg/m, Ø12 0.888 and Ø8 0.395
    assert!((rows[1].weight() - 3.0 * 5.94 * 1.578).abs() < 0.02, "{}", rows[1].weight());
    assert!((rows[0].weight() - 2.0 * 5.94 * 0.888).abs() < 0.02, "{}", rows[0].weight());
    assert!((rows[2].weight() - 40.0 * 1.488 * 0.395).abs() < 0.05, "{}", rows[2].weight());
}

#[test]
fn the_bars_lie_inside_the_stirrups_and_the_stirrups_in_the_middle_of_the_length() {
    let section = Profile::rectangle(0.3, 0.5).unwrap();
    let r = Reinforcement::default();
    let centres = r.centres(&section).unwrap();
    let lo = section.outer().iter().fold(glam::DVec2::splat(f64::INFINITY), |a, p| a.min(*p));
    // two on top, 30 + 8 + 6 from the top and the sides; three below with one in the middle
    let at: Vec<(i64, i64, i64)> = centres.iter().map(|(c, d)| (((c.x - lo.x) * 1000.0).round() as i64, ((c.y - lo.y) * 1000.0).round() as i64, (d * 1000.0).round() as i64)).collect();
    assert_eq!(at, [(44, 456, 12), (256, 456, 12), (46, 46, 16), (150, 46, 16), (254, 46, 16)]);
    // 40 stirrups at 150 take 5.85 of the 5.94 inside the cover: 45 left at each end
    let stirrups = r.stirrups(6.0);
    assert_eq!(stirrups.len(), 40);
    assert!((stirrups[0] - 0.075).abs() < 1e-9 && (stirrups[39] - 5.925).abs() < 1e-9 && (stirrups[1] - stirrups[0] - 0.15).abs() < 1e-9, "{stirrups:?}");
    assert!(r.stirrups(0.05).is_empty());
    assert_eq!(r.centres(&wedge()), Err(Refusal::NotRectangular));
}

#[test]
fn the_bars_of_a_beam_are_solids_inside_its_concrete() {
    use crate::element::LinearDef;
    use crate::profile::ProfileDef;
    let beam = LinearDef { role: Default::default(), start: glam::DVec3::new(1.0, 2.0, 3.0), end: glam::DVec3::new(7.0, 2.0, 3.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 };
    let r = Reinforcement::default();
    let solids = r.solids(&beam, &[]).unwrap();
    assert_eq!(solids.iter().filter(|(k, _)| *k == BarKind::Top).count(), 2);
    assert_eq!(solids.iter().filter(|(k, _)| *k == BarKind::Bottom).count(), 3);
    assert_eq!(solids.iter().filter(|(k, _)| *k == BarKind::Stirrup).count(), 40);
    // all of it lies inside the concrete, the cover from every face
    let (lo, hi) = solids.iter().fold((glam::DVec3::splat(f64::INFINITY), glam::DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), (_, s)| (lo.min(s.bounds().0), hi.max(s.bounds().1)));
    assert!((lo - glam::DVec3::new(1.03, 1.88, 2.78)).abs().max_element() < 1e-6 && (hi - glam::DVec3::new(6.97, 2.12, 3.22)).abs().max_element() < 1e-6, "{lo} {hi}");
    // a bottom bar: as long as the beam less its cover, 16 thick
    let (_, bar) = solids.iter().find(|(k, _)| *k == BarKind::Bottom).unwrap();
    let size = bar.bounds().1 - bar.bounds().0;
    assert!((size.x - 5.94).abs() < 1e-9 && (size.z - 0.016).abs() < 1e-3, "{size}");
    // a stirrup: a ring 8 thick round the section inside the cover
    let (_, stirrup) = solids.iter().find(|(k, _)| *k == BarKind::Stirrup).unwrap();
    let size = stirrup.bounds().1 - stirrup.bounds().0;
    assert!((size - glam::DVec3::new(0.008, 0.24, 0.44)).abs().max_element() < 1e-9, "{size}");
}

#[test]
fn a_nib_on_a_haunch_has_its_cage_in_the_block_over_that() {
    let of = |ring: &[(f64, f64)]| section_blocks(&Profile::new(ring.iter().copied().map(glam::DVec2::from).collect(), Vec::new()).unwrap());
    let nib = of(&[(0.0, 0.0), (0.2, 0.05), (0.2, 0.25), (0.0, 0.25)]).unwrap();
    assert_eq!(nib, [(glam::DVec2::new(0.0, 0.05), glam::DVec2::new(0.2, 0.25))]);
    // a beam with splayed sides: what stands over its foot
    assert_eq!(of(&[(0.0, 0.0), (0.4, 0.0), (0.3, 0.5), (0.1, 0.5)]).unwrap(), [(glam::DVec2::new(0.1, 0.0), glam::DVec2::new(0.3, 0.5))]);
    assert_eq!(of(&[(0.0, 0.0), (0.4, 0.0), (0.0, 0.4)]), None, "no block fits in a triangle");
}

#[test]
fn a_stepped_beam_has_a_stirrup_round_each_of_its_blocks_and_bars_in_their_corners() {
    use crate::element::LinearDef;
    use crate::profile::ProfileDef;
    let blocks = |shape: &bim_library::ProfileShape| section_blocks(&ProfileDef::Catalogue { designation: String::new(), shape: shape.clone() }.profile().unwrap()).unwrap();
    let l = bim_library::ProfileShape::Ledge { h: 0.6, b: 0.4, web: 0.25, left: 0.0, left_seat: 0.3, right_seat: 0.3, nib: 0.0, nib_h: 0.1 };
    assert_eq!(blocks(&l).len(), 2, "an L: its foot and its web");
    // a ring beam with a nib: block, web and nib
    let ring = bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 };
    let sizes: Vec<_> = blocks(&ring).iter().map(|(lo, hi)| (*hi - *lo) * 1000.0).map(|s| (s.x.round(), s.y.round())).collect();
    assert_eq!(sizes, [(500.0, 413.0), (400.0, 680.0), (250.0, 1030.0), (570.0, 150.0)]);
    let r = Reinforcement { top: Bars { count: 2, diameter: 0.016 }, bottom: Bars { count: 6, diameter: 0.02 }, spacing: 0.3, ..Default::default() };
    let beam = LinearDef { role: Default::default(), start: glam::DVec3::ZERO, end: glam::DVec3::new(7.17, 0.0, 0.0), profile: ProfileDef::Catalogue { designation: String::new(), shape: ring }, roll: 0.0 };
    let profile = beam.profile.profile().unwrap();
    let stretch = [Extra::Stirrups { from: 0.03, to: 1.2, diameter: 0.008, spacing: 0.15, sort: None }];
    let rows = r.rows(&profile, 7.17, &stretch).unwrap();
    assert_eq!(rows.iter().filter(|r| r.kind == BarKind::Stirrup).count(), 8, "a row per block, usual and in the stretch");
    // every bar and every stirrup lies in the concrete
    let concrete = crate::element::linear_solid(&beam, None, None).unwrap();
    let solids = r.solids(&beam, &stretch).unwrap();
    let listed: u32 = rows.iter().map(|r| r.count).sum();
    assert_eq!(solids.len(), listed as usize);
    for (kind, s) in solids.iter().filter(|(k, _)| *k != BarKind::Stirrup) {
        let left = crate::boolean(s, &concrete, crate::BooleanOp::Difference);
        assert_eq!(left.err(), Some(Refusal::Empty), "a {kind:?} bar sticks out");
    }
    // no two bars along it lie in each other
    let centres = r.centres(&profile).unwrap();
    for (i, a) in centres.iter().enumerate() {
        assert!(centres[..i].iter().all(|b| a.0.distance(b.0) > (a.1 + b.1) / 2.0), "{a:?} in {centres:?}");
    }
    assert_eq!(r.lines(&beam, &stretch, &[]).unwrap().iter().filter(|l| l.stirrup).count(), 4 * solids.iter().filter(|(k, _)| *k == BarKind::Stirrup).count());
}

#[test]
fn a_pile_cap_has_a_basket_with_the_ends_of_its_bars_bent_up() {
    use crate::element::LinearDef;
    use crate::ProfileDef;
    // 2200 × 3100, 1200 high: Ø25 along, 14Ø16 across, 5Ø12 on top both ways
    let r = Reinforcement { cover: 0.05, top: Bars { count: 5, diameter: 0.012 }, bottom: Bars { count: 13, diameter: 0.025 }, side: Bars { count: 14, diameter: 0.016 }, stirrup: 0.01, spacing: 0.2, basket: true, ..Default::default() };
    let section = Profile::rectangle(2.2, 3.1).unwrap();
    let rows = r.bars(&section, 1.2).unwrap();
    assert_eq!(rows.iter().map(|b| (b.kind, b.count)).collect::<Vec<_>>(), [(BarKind::Top, 5), (BarKind::Bottom, 13), (BarKind::Side, 14), (BarKind::Stirrup, 6), (BarKind::Top, 5)]);
    // along the 3100: 3.1 − 2 × (0.05 + 0.01) − 0.025, and two ends up to under the top bars:
    // 1.2 − 2 × 0.05 − 0.025 − 0.016 − 2 × 0.012
    assert!(matches!(rows[1].shape, BarShape::Hairpin(up, long) if (up - 1.035).abs() < 1e-9 && (long - 2.955).abs() < 1e-9), "{:?}", rows[1]);
    assert!((rows[1].length - 5.025).abs() < 1e-9 && (rows[2].length - (2.2 - 0.12 - 0.016 + 2.07)).abs() < 1e-9);
    assert!((rows[0].length - (3.1 - 0.12 - 0.012)).abs() < 1e-9 && (rows[4].length - (2.2 - 0.12 - 0.012)).abs() < 1e-9);
    // standing: three pieces for each bar in the underside, one on top, and the stirrups
    let cap = LinearDef { start: glam::DVec3::new(4.0, 5.0, -1.47), end: glam::DVec3::new(4.0, 5.0, -0.27), profile: ProfileDef::Rectangle { width: 2.2, height: 3.1 }, roll: 0.4, role: Default::default() };
    let solids = r.solids(&cap, &[]).unwrap();
    assert_eq!(solids.len(), 27 * 3 + 10 + 6);
    let volume: f64 = solids.iter().filter(|s| s.0 == BarKind::Side).map(|(_, s)| s.volume()).sum();
    let steel = std::f64::consts::PI * 0.016 * 0.016 / 4.0 * rows[2].length * 14.0;
    assert!((volume - steel).abs() < 0.05 * steel, "{volume} against {steel}");
    for (_, s) in &solids {
        let (lo, hi) = s.bounds();
        assert!(lo.z > -1.47 + 0.049 && hi.z < -0.27 - 0.049, "{lo} {hi}");
    }
    // no bar goes through another
    let lines = r.lines(&cap, &[], &[]).unwrap();
    assert_eq!(lines.iter().filter(|l| !l.stirrup).count(), 27 * 3 + 10);
    // too many beside each other are refused, and it is kept with the member
    assert_eq!(Reinforcement { side: Bars { count: 80, diameter: 0.025 }, ..r }.bars(&section, 1.2), Err(Refusal::BarsDoNotFit));
    let kept: Reinforcement = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(kept, r);
    assert!(!serde_json::to_string(&Reinforcement::default()).unwrap().contains("basket"));
}

/// A section without straight blocks to lay bars in.
fn wedge() -> Profile {
    Profile::new(vec![glam::DVec2::ZERO, glam::DVec2::new(0.4, 0.0), glam::DVec2::new(0.0, 0.4)], vec![]).unwrap()
}

#[test]
fn bars_that_do_not_fit_and_other_sections_are_refused() {
    let section = Profile::rectangle(0.2, 0.4).unwrap();
    let fits = Reinforcement { bottom: Bars { count: 3, diameter: 0.02 }, ..Default::default() };
    assert!(fits.bars(&section, 4.0).is_ok(), "3 Ø20 need 100 of the 124 inside the stirrups");
    let crowded = Reinforcement { bottom: Bars { count: 4, diameter: 0.02 }, ..Default::default() };
    assert_eq!(crowded.bars(&section, 4.0), Err(Refusal::BarsDoNotFit));
    assert_eq!(Reinforcement { cover: 0.2, ..Default::default() }.bars(&section, 4.0), Err(Refusal::BarsDoNotFit));
    assert_eq!(Reinforcement { spacing: 0.0, ..Default::default() }.bars(&section, 4.0), Err(Refusal::NotPositive));
    assert_eq!(Reinforcement::default().bars(&wedge(), 4.0), Err(Refusal::NotRectangular));
    let round = Reinforcement { bottom: Bars { count: 6, diameter: 0.016 }, ..Default::default() };
    assert!(round.bars(&Profile::circle(0.4).unwrap(), 4.0).is_ok(), "a round column has a cage of its own");
    // no top bars: only the bottom ones and the stirrups
    let rows = Reinforcement { top: Bars { count: 0, diameter: 0.0 }, ..Default::default() }.bars(&section, 4.0).unwrap();
    assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), [BarKind::Bottom, BarKind::Stirrup]);
}

#[test]
fn a_floor_has_a_net_below_and_one_on_top_inside_its_cover() {
    use glam::DVec2;
    // 6 × 4, 250 thick
    let outline = [DVec2::new(0.0, 0.0), DVec2::new(6.0, 0.0), DVec2::new(6.0, 4.0), DVec2::new(0.0, 4.0)];
    let nets = Nets::default();
    let bars = nets.bars(&outline, &[], 0.25, &Cover::default()).unwrap();
    let of = |top: bool, cross: bool| bars.iter().filter(|b| b.top == top && b.cross == cross).collect::<Vec<_>>();
    // below, along the 6 m: 3.93 of room takes 27 bars of 5.94; across: 5.93 takes 40 of 3.94
    let (main, cross) = (of(false, false), of(false, true));
    assert_eq!((main.len(), cross.len()), (27, 40));
    assert!((main[0].length() - 5.94).abs() < 1e-9 && (cross[0].length() - 3.94).abs() < 1e-9);
    // the main bars lie lowest, the cross bars on them; on top the other way round
    assert!((main[0].depth - 0.215).abs() < 1e-9 && (cross[0].depth - 0.205).abs() < 1e-9, "{} {}", main[0].depth, cross[0].depth);
    assert!((of(true, false)[0].depth - 0.034).abs() < 1e-9 && (of(true, true)[0].depth - 0.042).abs() < 1e-9);
    // the rows stand in the middle: as far from one edge as from the other
    assert!((main[0].a.y - (4.0 - main[26].a.y)).abs() < 1e-9 && main[0].a.y >= 0.035 - 1e-9);
    // the schedule: four rows, one per net and way
    let rows = net_rows(&bars);
    assert_eq!(rows.iter().map(|r| (r.kind, r.count)).collect::<Vec<_>>(), [(BarKind::NetBottom, 27), (BarKind::NetBottom, 40), (BarKind::NetTop, 27), (BarKind::NetTop, 40)]);
    // no top net, and what does not fit
    assert!(Nets { top: None, ..nets }.bars(&outline, &[], 0.25, &Cover::default()).unwrap().iter().all(|b| !b.top));
    assert_eq!(nets.bars(&outline, &[], 0.08, &Cover::default()), Err(Refusal::BarsDoNotFit));
    assert_eq!(Nets { cover: Some(0.0), ..nets }.bars(&outline, &[], 0.25, &Cover::default()), Err(Refusal::NotPositive));
}

#[test]
fn the_bars_of_a_net_stop_at_an_opening_and_follow_an_l_shape() {
    use glam::DVec2;
    let p = DVec2::new;
    let nets = Nets { top: None, ..Default::default() };
    // a hole of 1 × 1 in the middle of 6 × 4: the bars through it are two short ones
    let outline = [p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)];
    let hole = vec![p(2.5, 1.5), p(3.5, 1.5), p(3.5, 2.5), p(2.5, 2.5)];
    let bars = nets.bars(&outline, &[hole], 0.25, &Cover::default()).unwrap();
    let through: Vec<_> = bars.iter().filter(|b| !b.cross && (b.a.y - 2.0).abs() < 0.2).collect();
    assert!(!through.is_empty() && through.iter().all(|b| (b.length() - 2.44).abs() < 1e-9), "{through:?}");
    assert!(bars.iter().all(|b| !(b.a.x.min(b.b.x) < 3.0 && b.a.x.max(b.b.x) > 3.0 && (b.a.y - 2.0).abs() < 0.5 && !b.cross)));
    // an L: the bars along the long side are long in the wide part and short in the narrow one
    let l = [p(0.0, 0.0), p(6.0, 0.0), p(6.0, 2.0), p(3.0, 2.0), p(3.0, 4.0), p(0.0, 4.0)];
    let bars = nets.bars(&l, &[], 0.25, &Cover::default()).unwrap();
    let lengths: std::collections::BTreeSet<i64> = bars.iter().filter(|b| !b.cross).map(|b| (b.length() * 1000.0).round() as i64).collect();
    assert_eq!(lengths.into_iter().collect::<Vec<_>>(), [2940, 5940]);
}

#[test]
fn the_nets_of_a_slab_and_of_a_wall_are_rods_inside_them() {
    use crate::element::{Opening, PlanarDef, PlanarForm};
    use glam::{DVec2, DVec3};
    let bounds = |solids: &[(BarKind, crate::Solid)]| solids.iter().fold((DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)), |(lo, hi), (_, s)| (lo.min(s.bounds().0), hi.max(s.bounds().1)));
    let outline = vec![DVec2::new(1.0, 1.0), DVec2::new(7.0, 1.0), DVec2::new(7.0, 5.0), DVec2::new(1.0, 5.0)];
    let slab = PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None };
    let solids = Nets::default().solids(&slab, &[], &[], &Cover::default()).unwrap();
    assert_eq!(solids.len(), 2 * (27 + 40));
    let (lo, hi) = bounds(&solids);
    assert!((lo - DVec3::new(1.03, 1.03, 2.78)).abs().max_element() < 1e-3 && (hi - DVec3::new(6.97, 4.97, 2.97)).abs().max_element() < 1e-3, "{lo} {hi}");
    // a wall of 5 × 3, 200 thick, along y, with a door: the rods stay in it and out of the door
    let door = Opening { along: 2.0, sill: 0.0, width: 1.0, height: 2.1, framing: None };
    let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::new(2.0, 0.0), end: DVec2::new(2.0, 5.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
    let solids = Nets::default().solids(&wall, &[door], &[], &Cover::default()).unwrap();
    let (lo, hi) = bounds(&solids);
    assert!((lo - DVec3::new(1.93, 0.03, 0.03)).abs().max_element() < 1e-3 && (hi - DVec3::new(2.07, 4.97, 2.97)).abs().max_element() < 1e-3, "{lo} {hi}");
    assert!(solids.iter().all(|(_, s)| { let (lo, hi) = s.bounds(); !(lo.y < 2.5 && hi.y > 2.5 && lo.z < 1.0) }), "no rod through the door");
}

#[test]
fn stirrups_and_bars_drawn_over_a_stretch_of_a_beam_come_besides_its_usual_ones() {
    use crate::element::LinearDef;
    use crate::profile::ProfileDef;
    let section = Profile::rectangle(0.3, 0.5).unwrap();
    let r = Reinforcement::default();
    // stirrups Ø10 every 100 over the first 1.5 m, and 2 Ø20 below from 2 to 4 m
    let extras = [Extra::Stirrups { from: 0.0, to: 1.5, diameter: 0.01, spacing: 0.1, sort: None }, Extra::Bars { from: 2.0, to: 4.0, count: 2, diameter: 0.02, top: false, sort: None }];
    let stirrups = r.stirrups_in(6.0, &extras);
    // from the cover to 1.5: 1.47 takes 15 at 100; the usual ones stand only past 1.5
    assert_eq!(stirrups.iter().filter(|s| s.2 == Some(0)).count(), 15);
    assert!(stirrups.iter().filter(|s| s.2.is_none()).all(|s| s.0 > 1.5) && stirrups.iter().filter(|s| s.2.is_none()).count() == 30);
    let rows = r.rows(&section, 6.0, &extras).unwrap();
    assert_eq!(rows.iter().map(|r| (r.kind, r.count, (r.diameter * 1000.0).round() as i64)).collect::<Vec<_>>(), [(BarKind::Top, 2, 12), (BarKind::Bottom, 3, 16), (BarKind::Stirrup, 30, 8), (BarKind::Stirrup, 15, 10), (BarKind::Extra, 2, 20)]);
    assert!((rows[4].length - 2.0).abs() < 1e-12 && matches!(rows[3].shape, BarShape::Stirrup(w, h) if (w - 0.23).abs() < 1e-9 && (h - 0.43).abs() < 1e-9));
    // the bars lie a row inside the bottom ones: 30 + 8 + 16 + 20 + 10 above the underside
    let bars = r.extra_bars(&section, 6.0, &extras);
    assert_eq!(bars.len(), 2);
    assert!((bars[0].1.y + 0.25 - 0.084).abs() < 1e-9 && (bars[0].3, bars[0].4) == (2.0, 4.0), "{bars:?}");
    // as solids: 5 usual bars, 45 stirrups and the 2 drawn
    let beam = LinearDef { role: Default::default(), start: glam::DVec3::ZERO, end: glam::DVec3::new(6.0, 0.0, 0.0), profile: ProfileDef::Rectangle { width: 0.3, height: 0.5 }, roll: 0.0 };
    let solids = r.solids(&beam, &extras).unwrap();
    assert_eq!((solids.iter().filter(|s| s.0 == BarKind::Stirrup).count(), solids.iter().filter(|s| s.0 == BarKind::Extra).count()), (45, 2));
    // with no extras the rows are those of `bars`
    assert_eq!(r.rows(&section, 6.0, &[]).unwrap(), r.bars(&section, 6.0).unwrap());
    // too many bars beside each other, and a stretch outside the beam
    assert_eq!(r.rows(&section, 6.0, &[Extra::Bars { from: 2.0, to: 4.0, count: 9, diameter: 0.02, top: false, sort: None }]), Err(Refusal::BarsDoNotFit));
    assert_eq!(r.rows(&section, 6.0, &[Extra::Bars { from: 7.0, to: 8.0, count: 2, diameter: 0.02, top: false, sort: None }]), Err(Refusal::NotPositive));
}

#[test]
fn a_line_drawn_in_a_slab_carries_hairpins_or_straight_bars_along_it() {
    use crate::element::{PlanarDef, PlanarForm};
    use glam::DVec2;
    let p = DVec2::new;
    // a slab of 6 × 4 from (1, 1), 250 thick
    let slab = PlanarDef { form: PlanarForm::Slab { outline: vec![p(1.0, 1.0), p(7.0, 1.0), p(7.0, 5.0), p(1.0, 5.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None };
    let nets = Nets::default();
    // hairpins Ø8 every 150 along its first edge, legs of 600
    let hairpins = Extra::Line { a: p(0.0, 0.0), b: p(6.0, 0.0), diameter: 0.008, spacing: 0.15, length: 0.6, form: LineForm::Hairpin, sort: None };
    let bars = nets.laid(&slab, &[], &[hairpins], &Cover::default()).unwrap();
    let own: Vec<&NetBar> = bars.iter().filter(|b| b.extra == Some(0)).collect();
    assert_eq!(own.len(), 40);
    // each from 34 inside the edge 600 into the slab, a leg inside the top net and one inside the bottom one
    assert!(own.iter().all(|b| (b.a.y - 1.034).abs() < 1e-9 && (b.b.y - 1.634).abs() < 1e-9 && (b.depth - 0.05).abs() < 1e-9 && (b.drop - 0.146).abs() < 1e-9), "{:?}", own[0]);
    let rows = net_rows(&bars);
    assert_eq!(rows.len(), 5);
    assert!(rows[4].kind == BarKind::Extra && rows[4].count == 40 && matches!(rows[4].shape, BarShape::Hairpin(leg, apart) if (leg - 0.6).abs() < 1e-9 && (apart - 0.146).abs() < 1e-9));
    assert!((rows[4].length - 1.346).abs() < 1e-9);
    // three rods a hairpin
    assert_eq!(nets.solids(&slab, &[], &[hairpins], &Cover::default()).unwrap().iter().filter(|s| s.0 == BarKind::Extra).count(), 120);
    // straight bars Ø12 of 2 m on top over a line in the middle: half to each side
    let over = Extra::Line { a: p(3.0, 0.5), b: p(3.0, 3.5), diameter: 0.012, spacing: 0.15, length: 2.0, form: LineForm::Top, sort: None };
    let bars = nets.laid(&slab, &[], &[over], &Cover::default()).unwrap();
    let own: Vec<&NetBar> = bars.iter().filter(|b| b.extra == Some(0)).collect();
    assert_eq!(own.len(), 20);
    assert!(own.iter().all(|b| (b.a.x.min(b.b.x) - 3.0).abs() < 1e-9 && (b.a.x.max(b.b.x) - 5.0).abs() < 1e-9 && b.drop == 0.0 && b.top));
    // a line outside the slab makes nothing, and is refused
    let outside = Extra::Line { a: p(0.0, -3.0), b: p(6.0, -3.0), diameter: 0.008, spacing: 0.15, length: 0.6, form: LineForm::Bottom, sort: None };
    assert_eq!(nets.laid(&slab, &[], &[outside], &Cover::default()), Err(Refusal::BarsDoNotFit));
}

#[test]
fn the_nets_lie_inside_the_cover_of_each_face_of_their_element() {
    use super::super::CoverFace;
    use crate::element::{PlanarDef, PlanarForm};
    use glam::DVec2;
    let p = DVec2::new;
    let slab = PlanarDef { form: PlanarForm::Slab { outline: vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)], holes: Vec::new(), top: 3.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None };
    let nets = Nets::default();
    // 25 on top, 40 below, 35 at the sides, 60 at the right side
    let mut cover = Cover { top: 0.025, bottom: 0.04, side: 0.035, ..Cover::default() };
    cover.set(CoverFace::Side(1), 0.06);
    let bars = nets.laid(&slab, &[], &[], &cover).unwrap();
    let of = |top: bool, cross: bool| bars.iter().filter(|b| b.top == top && b.cross == cross).collect::<Vec<_>>();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    // the bars nearest each face: half their diameter inside its cover
    assert!(near(of(true, false)[0].depth, 0.025 + 0.004) && near(of(false, false)[0].depth, 0.25 - 0.04 - 0.005));
    // along the 6 m from 35 inside the left side to 60 inside the right one
    assert!(of(false, false).iter().all(|b| near(b.a.x.min(b.b.x), 0.035) && near(b.a.x.max(b.b.x), 5.94)));
    assert!(of(false, true).iter().all(|b| near(b.a.y.min(b.b.y), 0.035) && near(b.a.y.max(b.b.y), 3.965)));
    // and the bars across keep clear of the right side too
    let furthest = of(false, true).iter().map(|b| b.a.x).fold(0.0, f64::max);
    assert!(furthest <= 5.94 - 0.005 + 1e-9, "{furthest}");
    // hairpins along the right side start inside its cover
    let hairpins = Extra::Line { a: p(6.0, 0.0), b: p(6.0, 4.0), diameter: 0.008, spacing: 0.15, length: 0.6, form: LineForm::Hairpin, sort: None };
    let laid = nets.laid(&slab, &[], &[hairpins], &cover).unwrap();
    assert!(laid.iter().filter(|b| b.extra == Some(0)).all(|b| near(b.a.x, 5.936) && near(b.length(), 1.2 + b.drop)));
    // a cover of the nets' own goes before that of the element; an earlier file has one
    let own: Nets = serde_json::from_str(r#"{"cover":0.03,"bottom":{"diameter":0.01,"spacing":0.15}}"#).unwrap();
    assert_eq!(own.laid(&slab, &[], &[], &cover), own.laid(&slab, &[], &[], &Cover::default()));
    assert!(!serde_json::to_string(&nets).unwrap().contains("cover"));
    // covers that leave no room are refused
    assert_eq!(nets.laid(&slab, &[], &[], &Cover { top: 0.15, bottom: 0.1, ..cover }), Err(Refusal::BarsDoNotFit));
}

/// A wall of 5 × 3 along y from (2, 0), 200 thick, and the slab it stands on.
fn wall_on_a_slab() -> (crate::element::PlanarDef, Footing) {
    use crate::element::{PlanarDef, PlanarForm};
    use glam::DVec2;
    let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::new(2.0, 0.0), end: DVec2::new(2.0, 5.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
    (wall, Footing { top: 0.0, thickness: 0.25, cover: 0.03, under: 0.03, top_net: 0.016, inward_left: Some(true) })
}

#[test]
fn starter_bars_along_the_foot_of_a_wall_are_ls_inside_the_wall_and_its_slab() {
    let (wall, footing) = wall_on_a_slab();
    let nets = Nets::default();
    let starters = Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left: true, floor: 0, sort: None };
    let bars = nets.bent(&wall, &[], &[starters], &[footing], &Cover::default()).unwrap();
    // from the cover to the cover along 5 m, every 100: 50 bars
    assert_eq!(bars.len(), 50);
    for bar in &bars {
        let [top, corner, end] = bar.path[..] else { panic!("an L has three points") };
        // the leg standing up and the leg lying have the lengths asked
        assert!((top.distance(corner) - 0.9).abs() < 1e-9 && (corner.distance(end) - 0.8).abs() < 1e-9);
        // the standing leg lies inside the cover and the net of the left face, the lying one
        // runs to the left under the top net of the slab, inside its cover
        assert!((top.x - 0.046).abs() < 1e-9 && top.x == corner.x && end.x > corner.x && corner.y == end.y);
        assert!((corner.y + 0.05).abs() < 1e-9 && corner.y - 0.004 >= -0.25 + 0.03);
        assert!(top.y + 0.004 <= 3.0 - 0.03 && top.x + 0.004 <= 0.1 - 0.03);
    }
    // the schedule: one row of 50 bars cut to the sum of the legs, an L
    let rows = bent_rows(&bars);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].kind == BarKind::Extra && rows[0].count == 50 && (rows[0].length - 1.7).abs() < 1e-9 && matches!(rows[0].shape, BarShape::Starter(up, into) if (up - 0.9).abs() < 1e-9 && (into - 0.8).abs() < 1e-9), "{:?}", rows[0]);
    // two rods for each, and none of them leaves the wall except the leg lying in the slab
    let solids = nets.bent_solids(&wall, &[], &[starters], &[footing], &Cover::default()).unwrap();
    assert_eq!(solids.len(), 100);
    assert!(solids.iter().all(|(k, s)| *k == BarKind::Extra && s.bounds().1.z <= 3.0 - 0.03 && s.bounds().0.z >= -0.25 + 0.03 - 1e-9));
    // pointing right, the lying leg goes the other way; without a slab it lies the cover under the base
    let right = Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left: false, floor: 0, sort: None };
    let bars = nets.bent(&wall, &[], &[right], &[], &Cover::default()).unwrap();
    assert!(bars[0].path[2].x < bars[0].path[1].x && (bars[0].path[1].y + 0.034).abs() < 1e-9);
    // at the edge of a slab it lies in the slab, whichever side it was given
    for side in [true, false] {
        let edge = Footing { inward_left: Some(side), ..footing };
        for asked in [starters, right] {
            let bars = nets.bent(&wall, &[], &[asked], &[edge], &Cover::default()).unwrap();
            assert!(bars.iter().all(|b| (b.path[2].x > b.path[1].x) == side));
        }
    }
    // with slab on both sides it goes where it was given
    let both = Footing { inward_left: None, ..footing };
    assert!(nets.bent(&wall, &[], &[right], &[both], &Cover::default()).unwrap().iter().all(|b| b.path[2].x < b.path[1].x));
    // a door in the wall takes the bars standing in it away
    let door = crate::element::Opening { along: 2.0, sill: 0.0, width: 1.0, height: 2.1, framing: None };
    assert_eq!(nets.bent(&wall, &[door], &[starters], &[footing], &Cover::default()).unwrap().len(), 40);
    // legs that do not fit are refused: a slab leg under the slab's own bottom, a leg out of the wall's head
    let thin = Footing { thickness: 0.05, ..footing };
    assert_eq!(nets.bent(&wall, &[], &[starters], &[thin], &Cover::default()), Err(Refusal::BarsDoNotFit));
    let tall = Extra::Starters { diameter: 0.008, spacing: 0.1, up: 3.2, into: 0.8, left: true, floor: 0, sort: None };
    assert_eq!(nets.bent(&wall, &[], &[tall], &[footing], &Cover::default()), Err(Refusal::BarsDoNotFit));
}

#[test]
fn hairpins_over_the_head_of_a_wall_have_a_leg_down_each_face() {
    let (wall, footing) = wall_on_a_slab();
    let nets = Nets::default();
    let hairpins = Extra::HeadHairpins { diameter: 0.008, spacing: 0.1, leg: 0.3, sort: None };
    let bars = nets.bent(&wall, &[], &[hairpins], &[footing], &Cover::default()).unwrap();
    assert_eq!(bars.len(), 50);
    for bar in &bars {
        let [a, b, c, d] = bar.path[..] else { panic!("a hairpin has four points") };
        // 300 legs inside the nets of both faces, joined under the head's cover
        assert!((a.distance(b) - 0.3).abs() < 1e-9 && (c.distance(d) - 0.3).abs() < 1e-9 && (b.y - 2.966).abs() < 1e-9 && b.y == c.y);
        assert!(b.x > 0.0 && c.x < 0.0 && b.x + 0.004 <= 0.1 - 0.03 && -c.x + 0.004 <= 0.1 - 0.03);
    }
    let rows = bent_rows(&bars);
    assert!(rows.len() == 1 && rows[0].count == 50 && (rows[0].length - 0.696).abs() < 1e-9 && matches!(rows[0].shape, BarShape::Hairpin(leg, apart) if (leg - 0.3).abs() < 1e-9 && (apart - 0.096).abs() < 1e-9), "{:?}", rows);
    assert_eq!(nets.bent_solids(&wall, &[], &[hairpins], &[], &Cover::default()).unwrap().len(), 150);
    // a leg longer than the wall is high does not fit
    assert_eq!(nets.bent(&wall, &[], &[Extra::HeadHairpins { diameter: 0.008, spacing: 0.1, leg: 3.0, sort: None }], &[], &Cover::default()), Err(Refusal::BarsDoNotFit));
    // a slab has none of them
    let slab = crate::element::PlanarDef { form: crate::element::PlanarForm::Slab { outline: vec![glam::DVec2::ZERO, glam::DVec2::X, glam::DVec2::ONE], holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: Default::default(), slope: None }, thickness: 0.2, openings: Vec::new(), build_up: None };
    assert_eq!(nets.bent(&slab, &[], &[hairpins], &[], &Cover::default()), Ok(Vec::new()));
}

/// Whether `bars` lie in `outline` and out of `holes` with both their sides, no nearer an edge
/// than `cover`: looked at every 5 mm along them.
fn keep_clear(bars: &[NetBar], outline: &[glam::DVec2], holes: &[Vec<glam::DVec2>], cover: f64) -> Result<(), String> {
    use glam::DVec2;
    let off = |p: DVec2, ring: &[DVec2]| {
        (0..ring.len()).map(|k| (ring[k], ring[(k + 1) % ring.len()])).map(|(a, b)| (a + (b - a) * ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0)).distance(p)).fold(f64::INFINITY, f64::min)
    };
    for bar in bars {
        let way = (bar.b - bar.a).normalize();
        let steps = (bar.a.distance(bar.b) / 0.005).ceil();
        for k in 0..=steps as usize {
            for side in [-1.0, 1.0] {
                let p = bar.a.lerp(bar.b, k as f64 / steps) + way.perp() * (side * bar.diameter / 2.0);
                if !crate::predicates::even_odd(outline, p) || holes.iter().any(|h| crate::predicates::even_odd(h, p)) {
                    return Err(format!("{p} of {bar:?} lies outside the concrete"));
                }
                let nearest = holes.iter().map(|h| off(p, h)).fold(off(p, outline), f64::min);
                if nearest < cover - 1e-6 {
                    return Err(format!("{p} of {bar:?} is {nearest} from an edge"));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn the_cover_is_kept_square_to_a_sloping_and_a_round_edge() {
    use crate::element::{PlanarDef, PlanarForm};
    use glam::DVec2;
    let p = DVec2::new;
    // a side at 45 degrees: 30 along the bar would be 21 to the edge
    let outline = vec![p(0.0, 0.0), p(8.0, 0.0), p(5.0, 3.0), p(0.0, 3.0)];
    let bars = Nets::default().bars(&outline, &[], 0.25, &Cover::default()).unwrap();
    keep_clear(&bars, &outline, &[], 0.03).unwrap();
    // no more than the cover asks: Ø10 ends where its nearer corner is 30 from the edge
    let long = bars.iter().filter(|b| !b.top && !b.cross).min_by(|a, b| a.a.y.total_cmp(&b.a.y)).unwrap();
    let end = 8.0 - long.a.y - 0.03 * std::f64::consts::SQRT_2 - 0.005;
    assert!((long.a.x.max(long.b.x) - end).abs() < 1e-9, "{long:?} to {end}");
    // a side bowed out 375 mm, and one bowed in
    for bow in [0.25, -0.25] {
        let round = PlanarForm::Slab { outline: vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 3.0), p(0.0, 3.0)], holes: Vec::new(), top: 0.0, bulges: vec![0.0, bow, 0.0, 0.0], role: Default::default(), slope: None };
        let slab = PlanarDef { form: round, thickness: 0.25, openings: Vec::new(), build_up: None };
        let bars = Nets::default().laid(&slab, &[], &[], &Cover::default()).unwrap();
        let edge = Nets::plate(&slab, &[]).unwrap().outline;
        // (three straight sides, and the bowed one in chords)
        assert!(edge.len() > 6 && !bars.is_empty(), "{} corners", edge.len());
        keep_clear(&bars, &edge, &[], 0.03).unwrap();
    }
}

#[test]
fn a_bar_that_passes_beside_an_opening_is_laid_aside_and_not_broken() {
    use glam::DVec2;
    let p = DVec2::new;
    let nets = Nets { top: None, ..Default::default() };
    let outline = vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)];
    let whole = nets.bars(&outline, &[], 0.25, &Cover::default()).unwrap();
    // an opening whose side lies 10 mm beside one of the bars
    let beside = whole.iter().filter(|b| !b.cross).nth(12).unwrap().a.y;
    let hole = vec![p(2.0, beside + 0.01), p(3.0, beside + 0.01), p(3.0, beside + 0.8), p(2.0, beside + 0.8)];
    let bars = nets.bars(&outline, std::slice::from_ref(&hole), 0.25, &Cover::default()).unwrap();
    keep_clear(&bars, &outline, std::slice::from_ref(&hole), 0.03).unwrap();
    // it is whole, 30 clear of the opening
    let moved = bars.iter().filter(|b| !b.cross).find(|b| (b.a.y - (beside + 0.01 - 0.035)).abs() < 1e-9).expect("the bar set aside");
    assert!((moved.length() - 5.94).abs() < 1e-9, "{moved:?}");
    // and no other bar was moved
    assert!(bars.iter().filter(|b| !b.cross && b.a.y < beside - 0.05).all(|b| whole.iter().any(|w| w.a == b.a && w.b == b.b)));
    // along the inner edge of an L the same: every bar under it is whole
    let l = vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, beside + 0.01), p(3.0, beside + 0.01), p(3.0, 4.0), p(0.0, 4.0)];
    let bars = nets.bars(&l, &[], 0.25, &Cover::default()).unwrap();
    keep_clear(&bars, &l, &[], 0.03).unwrap();
    let under = whole.iter().filter(|b| !b.cross && b.a.y < beside + 1e-9).count();
    assert_eq!(bars.iter().filter(|b| !b.cross && (b.length() - 5.94).abs() < 1e-9).count(), under);
}

#[test]
fn no_bar_leaves_the_concrete_where_openings_overlap_or_reach_past_it() {
    use crate::element::{Opening, PlanarDef, PlanarForm};
    use glam::DVec2;
    let p = DVec2::new;
    let rectangle = |a: DVec2, b: DVec2| vec![a, p(b.x, a.y), b, p(a.x, b.y)];
    // two holes that lie over each other: what is in both is open too
    let outline = rectangle(p(0.0, 0.0), p(6.0, 4.0));
    let holes = [rectangle(p(1.0, 1.0), p(3.0, 3.0)), rectangle(p(2.0, 0.8), p(4.0, 2.0))];
    let bars = Nets::default().bars(&outline, &holes, 0.25, &Cover::default()).unwrap();
    keep_clear(&bars, &outline, &holes, 0.03).unwrap();
    // an opening drawn higher than its wall, and one past its end
    let wall = PlanarDef { form: PlanarForm::Wall { start: DVec2::ZERO, end: p(5.0, 0.0), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None };
    let opening = |along: f64, sill: f64| Opening { along, sill, width: 1.0, height: 2.1, framing: None };
    let openings = [opening(1.0, 1.5), opening(4.5, 0.4)];
    let bars = Nets::default().laid(&wall, &openings, &[], &Cover::default()).unwrap();
    let holes: Vec<_> = openings.iter().map(|o| rectangle(p(o.along, o.sill), p(o.along + o.width, o.sill + o.height))).collect();
    keep_clear(&bars, &rectangle(DVec2::ZERO, p(5.0, 3.0)), &holes, 0.03).unwrap();
}

#[test]
fn starters_keep_the_cover_beside_a_door() {
    let (wall, footing) = wall_on_a_slab();
    let starters = Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left: true, floor: 0, sort: None };
    // the bars stand at 50, 150 and so on: a door from 1960 to 2960 has one 10 mm beside it
    let door = crate::element::Opening { along: 1.96, sill: 0.0, width: 1.0, height: 2.1, framing: None };
    let bars = Nets::default().bent(&wall, &[door], &[starters], &[footing], &Cover::default()).unwrap();
    assert!(bars.iter().all(|b| b.along + 0.004 <= 1.96 - 0.03 + 1e-9 || b.along - 0.004 >= 2.96 + 0.03 - 1e-9), "{:?}", bars.iter().map(|b| b.along).collect::<Vec<_>>());
    // it is set aside, not left out
    assert_eq!(bars.len(), 40);
    assert!(bars.iter().any(|b| (b.along - 1.926).abs() < 1e-9));
}

#[test]
fn stretches_of_stirrups_that_overlap_have_no_two_in_one_place() {
    let r = Reinforcement::default();
    let section = Profile::rectangle(0.3, 0.5).unwrap();
    let stretch = |from: f64, to: f64| Extra::Stirrups { from, to, diameter: 0.01, spacing: 0.1, sort: None };
    // from 1 to 2 and from 1.5 to 2.5, both every 100: six places are in both
    let extras = [stretch(1.0, 2.0), stretch(1.5, 2.5)];
    let mut at: Vec<f64> = r.stirrups_in(6.0, &extras).iter().map(|s| s.0).collect();
    at.sort_by(f64::total_cmp);
    assert!(at.windows(2).all(|w| w[1] - w[0] > 0.009), "{at:?}");
    let rows = r.rows(&section, 6.0, &extras).unwrap();
    assert_eq!(rows.iter().filter(|r| r.kind == BarKind::Stirrup && r.extra.is_some()).map(|r| r.count).collect::<Vec<_>>(), [11, 5]);
    // the same stretch drawn twice still opens, and counts once
    let twice = [stretch(1.0, 2.0), stretch(1.0, 2.0)];
    let rows = r.rows(&section, 6.0, &twice).unwrap();
    assert_eq!(rows.iter().filter(|r| r.kind == BarKind::Stirrup && r.extra.is_some()).map(|r| r.count).collect::<Vec<_>>(), [11]);
}
