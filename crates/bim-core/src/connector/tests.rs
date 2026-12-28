use super::*;

#[test]
fn the_cage_of_a_beam_cut_off_at_the_side_of_another_ends_before_the_cut() {
    let beam = |a: DVec3, b: DVec3| crate::Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.4, height: 0.5 }, roll: 0.0, role: Default::default() });
    // square to the side of the other, and askew to it; cut off at its end, and at its start
    for (away, turned) in [(DVec3::new(4.0, 0.0, 0.0), false), (DVec3::new(4.0, 2.0, 0.0), false), (DVec3::new(4.0, 2.0, 0.0), true)] {
        let mut m = crate::Model::default();
        let through = m.add(crate::Element::in_project(&m.grid.clone(), "Through", None, beam(DVec3::new(0.0, -3.0, 0.0), DVec3::new(0.0, 3.0, 0.0)))).unwrap();
        let (a, b) = if turned { (DVec3::ZERO, away) } else { (away, DVec3::ZERO) };
        let mut e = crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(a, b));
        e.reinforcement = Some(crate::reinforcement::Reinforcement { spacing: 0.1, ..Default::default() });
        let id = m.add(e).unwrap();
        assert!(m.tongues(id).is_empty());
        m.add(crate::Element::in_project(&m.grid.clone(), "Butt", None, crate::Shape::Connection(crate::ConnectionDef::new(crate::ConnectionKind::Butt, through, id)))).unwrap();
        let tongues = m.tongues(id);
        assert!(tongues.len() == 1 && !tongues[0].is_left(), "{tongues:?}");
        let parts = m.evaluate(id).unwrap();
        let bars: Vec<&crate::Part> = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).collect();
        assert!(bars.len() > 30, "{}", bars.len());
        for bar in &bars {
            let steel = bar.solid.volume();
            assert!((steel - shared(&bar.solid, &parts[0].solid)).abs() < 1e-3 * steel, "{away} {turned}: {:?} sticks out", bar.solid.bounds());
        }
        // and it is listed as it is made
        let e = m.get(id).unwrap();
        let crate::Shape::Linear(l) = &e.shape else { panic!() };
        let rows = e.reinforcement.as_ref().unwrap().rows_cut(&l.profile.profile().unwrap(), away.length(), &e.extras, &tongues).unwrap();
        assert_eq!(rows.iter().map(|r| r.count as usize).sum::<usize>(), bars.len(), "{rows:?}");
    }
}

#[test]
fn an_end_with_several_connections_is_cut_by_the_one_that_leaves_it_shortest() {
    let line = |a: DVec3, b: DVec3, width: f64| crate::Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width, height: 0.5 }, roll: 0.0, role: Default::default() });
    let mut m = crate::Model::default();
    let grid = m.grid;
    let add = |m: &mut crate::Model, shape| m.add(crate::Element::in_project(&grid, "Member", None, shape)).unwrap();
    let through = add(&mut m, line(DVec3::ZERO, DVec3::new(0.0, 6.0, 0.0), 0.6));
    let other = add(&mut m, line(DVec3::new(-6.0, -1.0, 0.0), DVec3::ZERO, 0.4));
    let id = add(&mut m, line(DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0), 0.4));
    let mut e = m.get(id).unwrap().clone();
    e.reinforcement = Some(Default::default());
    m.edit_connected(vec![e], &[]).unwrap();
    // cut at the side of the beam square to it, and joined with the one it runs on in, whichever
    // of the two is made first: concrete and cage both end at the side of the beam
    let kinds = [(crate::ConnectionKind::Butt, through), (crate::ConnectionKind::Mitre, other)];
    for order in [[0, 1], [1, 0]] {
        let mut m = m.clone();
        for (kind, with) in order.map(|i| kinds[i]) {
            add(&mut m, crate::Shape::Connection(crate::ConnectionDef::new(kind, with, id)));
        }
        let parts = m.evaluate(id).unwrap();
        let concrete = parts[0].solid.bounds().0.x;
        let cage = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds().0.x).fold(f64::INFINITY, f64::min);
        assert!((concrete - 0.3).abs() < 1e-6 && cage > concrete && cage - concrete < 0.05, "{order:?} {concrete} {cage}");
        assert!(shared(&parts[0].solid, &m.evaluate(through).unwrap()[0].solid) < 1e-6);
    }
}

#[test]
fn precast_beams_rest_on_each_others_end_and_may_turn_a_little() {
    let seat = bim_library::joint::entry("precast.lap.beams").unwrap().joint.with(P::Height, 0.413).with(P::Anchor, 0.55).with(P::Gauge, 0.2);
    let ring = ProfileDef::Catalogue { designation: "ring".into(), shape: bim_library::ProfileShape::Ledge { h: 1.03, b: 0.5, web: 0.25, left: 0.1, left_seat: 0.413, right_seat: 0.68, nib: 0.07, nib_h: 0.15 } };
    let mut m = crate::Model::default();
    // two beams of a bent front: they turn 3 degrees
    let turn = 3f64.to_radians();
    let beam = |a: DVec3, b: DVec3| crate::Shape::Linear(LinearDef { start: a, end: b, profile: ring.clone(), roll: 0.0, role: Default::default() });
    let at = DVec3::new(5.0, 5.0, 0.5);
    let ids = [(at - DVec3::X * 3.0, at), (at, at + DVec3::new(turn.cos(), turn.sin(), 0.0) * 3.0)].map(|(a, b)| m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(a, b))).unwrap());
    let whole: Vec<f64> = ids.iter().map(|id| m.evaluate(*id).unwrap()[0].solid.volume()).collect();
    let (joint, _) = m.connect_with(&ids, &seat, "Seat").unwrap();
    let parts = m.evaluate(joint).unwrap();
    let bars: Vec<_> = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds()).collect();
    assert_eq!(bars.len(), 2);
    // 200 apart over the seat: one goes up in the web, the other ends under the top of the ledge
    let mut tops: Vec<f64> = bars.iter().map(|(_, hi)| hi.z + 0.015).collect();
    tops.sort_by(f64::total_cmp);
    assert!((bars[0].0.y - bars[1].0.y).abs() > 0.19 && (tops[0] - 0.67).abs() < 0.01 && (tops[1] - 0.698).abs() < 0.01, "{bars:?}");
    let after: Vec<Solid> = ids.iter().map(|id| m.evaluate(*id).unwrap().remove(0).solid).collect();
    // the first reaches 110 past the meeting point under the seat, the second as far back over it
    assert!((after[0].bounds().1.x - 5.11).abs() < 0.01 && (after[1].bounds().0.x - 4.89).abs() < 0.01, "{:?} {:?}", after[0].bounds(), after[1].bounds());
    assert!(after.iter().zip(&whole).all(|(s, v)| (s.volume() - v).abs() < 0.05), "{whole:?}");
    // they do not run into each other
    assert_eq!(crate::boolean(&after[0], &after[1], crate::BooleanOp::Intersection).err(), Some(Refusal::Empty));
    // their reinforcement stays in what is left of their ends, and is listed as it is made
    // (without starter bars, whose ducts cross those of a full cage)
    let mut caged = m.clone();
    caged.remove(joint);
    caged.connect_with(&ids, &seat.with(P::Bolt, 0.0), "Seat").unwrap();
    for id in ids {
        let mut e = caged.get(id).unwrap().clone();
        e.reinforcement = Some(crate::reinforcement::Reinforcement { spacing: 0.1, ..Default::default() });
        caged.edit_connected(vec![e], &[]).unwrap();
        let tongues = caged.tongues(id);
        assert_eq!(tongues.len(), 1, "{tongues:?}");
        // on the beam's line half the seat and the joint from where they meet, though the cut
        // is askew to a beam that turns
        let deep = if tongues[0].from + tongues[0].to < 3.0 { tongues[0].cut } else { 3.0 - tongues[0].cut };
        assert!((deep - 0.13).abs() < 2e-3, "{tongues:?}");
        let e = caged.get(id).unwrap();
        let parts = caged.evaluate(id).unwrap();
        let bars: Vec<&crate::Part> = parts.iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).collect();
        assert!(bars.len() > 90, "{}", bars.len());
        for bar in &bars {
            let steel = bar.solid.volume();
            let within = crate::boolean(&bar.solid, &parts[0].solid, crate::BooleanOp::Intersection).map_or(0.0, |s| s.volume());
            assert!((steel - within).abs() < 1e-3 * steel, "{:?} sticks out of {id:?}", bar.solid.bounds());
        }
        let crate::Shape::Linear(l) = &e.shape else { panic!() };
        let rows = e.reinforcement.unwrap().rows_cut(&l.profile.profile().unwrap(), 3.0, &e.extras, &tongues).unwrap();
        assert_eq!(rows.iter().map(|r| r.count as usize).sum::<usize>(), bars.len(), "{rows:?}");
    }
    let ends = |id: crate::ElementId, up: bool| caged.evaluate(id).unwrap().iter().filter(|p| p.class == crate::reinforcement::BAR_CLASS).map(|p| p.solid.bounds()).filter(|(lo, hi)| hi.x - lo.x > 1.0 && (lo.z > 0.4) == up).map(|(_, hi)| hi.x).fold(0.0, f64::max);
    assert!((ends(ids[0], false) - 5.08).abs() < 0.01 && (ends(ids[0], true) - 4.84).abs() < 0.02, "on into the tongue below, short of the cut above");
    // the other way round the second carries the first
    let flipped = seat.with(P::Flip, 1.0);
    let mut m = m.clone();
    m.remove(joint);
    m.connect_with(&ids, &flipped, "Seat").unwrap();
    assert!(m.evaluate(ids[0]).unwrap()[0].solid.bounds().1.x > 5.10);
    // a whole row at once, in whatever order it was picked: each beam carries the next
    let ahead = at + DVec3::new(turn.cos(), turn.sin(), 0.0) * 3.0;
    let third = m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(ahead, ahead + DVec3::new((2.0 * turn).cos(), (2.0 * turn).sin(), 0.0) * 3.0))).unwrap();
    let mut groups = m.connector_groups(&[third, ids[0], ids[1]], &seat);
    groups.sort();
    assert_eq!(groups, vec![vec![ids[0], ids[1]], vec![ids[1], third]]);
    // at a bend of 14 degrees they still rest on each other and stay clear of each other
    let bend = 14f64.to_radians();
    let mut m = m.clone();
    let bent = [(at + DVec3::Y * 20.0 - DVec3::X * 3.0, at + DVec3::Y * 20.0), (at + DVec3::Y * 20.0, at + DVec3::Y * 20.0 + DVec3::new(bend.cos(), bend.sin(), 0.0) * 3.0)].map(|(a, b)| m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(a, b))).unwrap());
    m.connect_with(&bent, &seat.with(P::Gauge, 0.15), "Seat").unwrap();
    let after: Vec<Solid> = bent.iter().map(|id| m.evaluate(*id).unwrap().remove(0).solid).collect();
    assert_eq!(crate::boolean(&after[0], &after[1], crate::BooleanOp::Intersection).err(), Some(Refusal::Empty));
    // beams at a corner are refused
    let away = m.add(crate::Element::in_project(&m.grid.clone(), "Beam", None, beam(at, at + DVec3::Y * 3.0))).unwrap();
    assert!(m.connect_with(&[ids[0], away], &seat, "Seat").is_err());
}
use bim_library::joint::catalogue;

/// `check` of every connector of the catalogue, over four threads; what is wrong, by key.
fn each(check: impl Fn(&Joint) -> Result<(), String> + Sync) -> Vec<String> {
    let all = catalogue();
    std::thread::scope(|scope| {
        let check = &check;
        let work: Vec<_> = (0..4).map(|t| scope.spawn(move || all.iter().skip(t).step_by(4).filter_map(|e| check(&e.joint).err().map(|why| format!("{}: {why}", e.key))).collect::<Vec<_>>())).collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    })
}

#[test]
fn a_ribbed_end_plate_has_a_rib_on_every_flange_it_stands_out_past_clear_of_its_bolts() {
    let plates = |parts: &[PartSolid]| parts.iter().filter(|p| p.class == PLATE).cloned().collect::<Vec<_>>();
    // what a connector has more than it has without ribs: a rib is thin across the web
    let ribs = |j: &Joint, members: &[Member]| {
        let all = plates(&cuts(j, members).unwrap().parts);
        let plain = plates(&cuts(&j.with(P::PlateRibs, 0.0), members).unwrap().parts).len();
        let bolts: Vec<Solid> = cuts(j, members).unwrap().parts.into_iter().filter(|p| p.class == BOLT).map(|p| p.solid).collect();
        let new: Vec<Solid> = all.into_iter().map(|p| p.solid).filter(|s| { let (lo, hi) = s.bounds(); hi.y - lo.y < 0.011 && hi.x - lo.x < 0.3 }).collect();
        assert!(new.iter().all(|r| bolts.iter().all(|b| shared(r, b) == 0.0)), "a rib through a bolt");
        assert_eq!(plates(&cuts(j, members).unwrap().parts).len() - plain, new.len());
        new
    };
    let steel = |from: [f64; 3], to: [f64; 3], profile: &str, roll: f64| Member::of(&LinearDef { start: from.into(), end: to.into(), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() }).unwrap();
    let column = steel([0.0, 0.0, -2.0], [0.0, 0.0, 2.0], "HEB 300", std::f64::consts::FRAC_PI_2);
    let beam = steel([0.0, 0.0, 0.0], [3.0, 0.0, 0.0], "IPE 400", 0.0);
    let entry = |key: &str| bim_library::joint::entry(key).unwrap().joint;
    let j = entry("steel.end-plate.rib");
    let one = ribs(&j, &[column.clone(), beam.clone()]);
    assert_eq!(one.len(), 1);
    // from the plate's face on the flange to its edge, 90 up and 155 along
    let (lo, hi) = one[0].bounds();
    assert!((lo.x - 0.17).abs() < 1e-6 && (hi.x - lo.x - 0.155).abs() < 1e-6 && (lo.z - 0.2).abs() < 1e-6 && (hi.z - 0.29).abs() < 1e-6, "{lo} {hi}");
    assert_eq!(ribs(&entry("steel.end-plate.ribs"), &[column.clone(), beam.clone()]).len(), 2);
    // its own length and thickness
    let own = ribs(&j.with(P::RibLength, 0.12).with(P::RibThickness, 0.01), &[column.clone(), beam.clone()]);
    let (lo, hi) = own[0].bounds();
    assert!((hi.x - lo.x - 0.12).abs() < 1e-6 && (hi.y - lo.y - 0.01).abs() < 1e-6);
    // a plate flush with the beam has no place for one, nor a bolt in the middle of the plate
    assert!(ribs(&j.with(P::Top, 0.0), &[column.clone(), beam]).is_empty());
    // on a rafter they follow its slope: against the plate and on the flange, not in either
    let rafter = steel([0.0, 0.0, 0.0], [3.0, 0.0, 0.6], "IPE 400", 0.0);
    let made = cuts(&entry("steel.end-plate.ribs"), &[column.clone(), rafter.clone()]).unwrap();
    let on = ribs(&entry("steel.end-plate.ribs"), &[column, rafter.clone()]);
    assert_eq!(on.len(), 2);
    let end = made.trims.iter().find(|t| t.0 == 1).unwrap();
    let body = crate::join::finish(&rafter, (end.1 == MemberEnd::Start).then_some(end.2), (end.1 == MemberEnd::End).then_some(end.2), &[], &[]).unwrap();
    for rib in &on {
        assert!(shared(rib, &body) < 1e-7, "a rib in the rafter");
        assert!(made.parts.iter().filter(|p| p.class == PLATE && p.solid.volume() > 2e-3).all(|p| shared(rib, &p.solid) < 1e-7), "a rib in the plate");
        assert!(shared(&rib.translated(-DVec3::X * 0.002), made.parts.iter().filter(|p| p.class == PLATE).map(|p| &p.solid).max_by(|a, b| a.volume().total_cmp(&b.volume())).unwrap()) > 0.0, "a rib off the plate");
    }
}

#[test]
fn a_connector_has_real_bolts_of_its_class_and_length_which_may_be_turned_round() {
    let entry = |key: &str| bim_library::joint::entry(key).unwrap().joint;
    let made = |j: &Joint| cuts(j, &example(j).iter().map(Member::of).collect::<Result<Vec<_>, _>>().unwrap()).unwrap();
    let names = |j: &Joint| made(j).bolts.iter().map(|b| format!("{} {}", b.name(), b.grade.name())).collect::<Vec<_>>();
    let j = entry("steel.end-plate.flush");
    // through a flange of 12 and a plate of 15: 27 + 6 of washers + a nut of 18 + a thread
    assert_eq!(names(&j), ["M20 × 55 8.8"; 4]);
    assert_eq!(names(&j.with(P::BoltGrade, Grade::Hv.code())), ["M20 × 55 10.9 HV"; 4]);
    assert_eq!(names(&j.typed(P::Bolt, 16.0).unwrap().with(P::Washers, 1.0)), ["M16 × 50 8.8"; 4]);
    // its head on the plate, or in the column
    let heads = |j: &Joint| {
        let r = made(j);
        let bolt = r.parts.iter().find(|p| p.class == BOLT).unwrap().solid.bounds();
        (bolt.0.x, bolt.1.x)
    };
    let (a, b) = (heads(&j), heads(&j.with(P::BoltTurn, 1.0)));
    // (a head of 12.5 against a nut of 18 with the end of the thread)
    assert!(a.1 < b.1 - 0.004 && a.0 < b.0 - 0.004 && ((a.1 - a.0) - (b.1 - b.0)).abs() < 1e-9, "{a:?} {b:?}");
    // two beams on both sides of a web share their bolts: a plate on each side
    let two = entry("steel.three.web-end-plate");
    let r = made(&two);
    assert_eq!((r.bolts.len(), r.parts.iter().filter(|p| p.class == BOLT).count()), (4, 4));
    let plate = two.get(P::Thickness);
    assert!(r.bolts.iter().all(|b| b.length > 2.0 * plate + 0.0075 + 0.018), "{:?}", r.bolts[0]);
    // angles of timber: two, each screwed as often to the beam as to what it ends on
    let angles = entry("timber.angles.beam");
    let r = made(&angles);
    let screws = r.parts.iter().filter(|p| p.class == BOLT).count();
    assert_eq!((r.parts.iter().filter(|p| p.class == PLATE).count(), screws), (4, 4 * angles.count(P::Rows)));
    assert_eq!(made(&entry("timber.angles.one")).parts.iter().filter(|p| p.class == BOLT).count(), screws / 2);
    // on a post they are under and over the beam, no wider than it is
    let r = made(&entry("timber.angles.post"));
    let (lo, hi) = r.parts.iter().filter(|p| p.class == PLATE).map(|p| p.solid.bounds()).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
    assert!((hi.z - 0.21).abs() < 1e-6 && (lo.z + 0.21).abs() < 1e-6 && (hi.y - lo.y - 0.1).abs() < 1e-6, "{lo} {hi}");
    // on a tube they may be set from one side: they open out behind its wall, in the tube
    let blind = entry("steel.end-plate.blind");
    let r = made(&blind);
    assert_eq!((r.bolts.len(), r.bolts.iter().all(|b| b.kind == bim_library::bolt::Kind::Blind && b.nuts() == 0)), (4, true));
    let column = Member::of(&example(&blind)[0]).unwrap();
    let wall = steel_under(&column, DVec3::new(0.1, 0.05, 0.0), DVec3::X);
    assert!((0.004..0.02).contains(&wall), "{wall}");
    for bolt in r.parts.iter().filter(|p| p.class == BOLT) {
        let (lo, hi) = bolt.solid.bounds();
        assert!(lo.x > 0.0 && lo.x < 0.1 - wall - 0.02 && hi.x > 0.1 + blind.get(P::Thickness), "{lo} {hi}");
    }
    // switched off, it has bolts with a nut again in the usual hole
    let plain = blind.typed(P::Blind, 0.0).unwrap();
    assert_eq!((plain.shown(P::Hole), plain.typed(P::Blind, 1.0).unwrap().shown(P::Hole)), (18.0, 26.0));
    assert!(blind.typed(P::Hole, 20.0).is_none() && blind.typed(P::Bolt, 30.0).is_none() && blind.typed(P::BoltGrade, Grade::Hv.code()).is_none());
    assert_eq!(blind.typed(P::Bolt, 20.0).unwrap().shown(P::Hole), 33.0);
    assert!(blind.idle(P::Washers) && blind.idle(P::BoltTurn) && !plain.idle(P::Washers));
    // the angles of a cleat are drilled: their body is less than the angle
    let cleats = entry("steel.cleats.double");
    let (t, leg) = (cleats.get(P::Thickness), cleats.get(P::Leg));
    let r = made(&cleats);
    let angle = r.parts.iter().find(|p| p.class == PLATE).unwrap();
    let (lo, hi) = angle.solid.bounds();
    let hole = Profile::new(disc(cleats.get(P::Hole) / 2.0), Vec::new()).unwrap().area();
    let whole = (2.0 * leg - t) * t * (hi.z - lo.z);
    assert!((whole - angle.solid.volume() - 2.0 * cleats.get(P::Rows) * hole * t).abs() < 1e-9, "{} of {whole}", angle.solid.volume());
}

#[test]
fn a_hole_can_be_drilled_in_every_steel_profile() {
    let bad: Vec<String> = bim_library::profile::steel_profiles()
        .iter()
        .filter(|p| matches!(p.shape, bim_library::ProfileShape::I { .. } | bim_library::ProfileShape::U { .. }))
        .filter(|p| {
            let m = Member::of(&LinearDef { start: DVec3::ZERO, end: DVec3::X, profile: ProfileDef::steel(&p.designation).unwrap(), roll: 0.0, role: Default::default() }).unwrap();
            let axes = Axes::new(DVec3::new(0.5, -0.5, 0.0), DVec3::X, DVec3::Y).unwrap();
            let hole = Solid::extrude(&Profile::new(disc(0.009), Vec::new()).unwrap(), &axes, 1.0).unwrap();
            crate::join::finish(&m, None, None, &[], &[hole]).is_err()
        })
        .map(|p| p.designation.clone())
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn every_connector_of_the_catalogue_is_made_whole_and_its_plates_touch_and_do_not_clash() {
    let wrong = each(|j| {
        let j = &*precast::between(j);
        let parts = preview(j).map_err(|why| format!("{why:?}"))?;
        for p in &parts {
            let (lo, hi) = p.solid.bounds();
            if p.solid.volume() <= 0.0 || (hi - lo).max_element() > 3.0 {
                return Err(format!("a {} of {} m³, {lo} {hi}", p.class, p.solid.volume()));
            }
        }
        let (members, rest) = parts.split_at(usize::from(j.members));
        // a head, a washer or a nut stands free of the steel round it, and is held by some
        // (an anchor stands in its foundation)
        if j.of == Material::Steel && j.form != Form::Foot {
            let bolts: Vec<&PartSolid> = rest.iter().filter(|p| p.class == BOLT).collect();
            for (i, bolt) in bolts.iter().enumerate() {
                let (lo, hi) = bolt.solid.bounds();
                for other in parts.iter().filter(|o| !std::ptr::eq(*o, *bolt) && !matches!(o.material.as_deref(), Some("concrete" | "grout" | crate::precast::IN_SITU))).filter(|o| o.class != BOLT || !bolts[..i].iter().any(|b| std::ptr::eq(*b, *o))) {
                    let (a, b) = other.solid.bounds();
                    if (a - hi).max(lo - b).max_element() > -1e-6 {
                        continue;
                    }
                    let both = shared(&bolt.solid, &other.solid);
                    if both > 2e-8 {
                        return Err(format!("a bolt at {lo} {hi} with {:.0} mm³ in a {} {:?}", both * 1e9, other.class, other.solid.bounds()));
                    }
                }
            }
        }
        for (i, a) in members.iter().enumerate() {
            for b in &members[..i] {
                let both = shared(&a.solid, &b.solid);
                if both > 4e-6 {
                    return Err(format!("two members with {:.1} cm³ in each other", both * 1e6));
                }
            }
        }
        for plate in rest.iter().filter(|p| p.class == PLATE) {
            let (lo, hi) = plate.solid.bounds();
            // it lies against a member or another plate
            let near = |other: &PartSolid| {
                let (a, b) = other.solid.bounds();
                (a - hi).max(lo - b).max_element() < 0.002
            };
            if !parts.iter().any(|o| !std::ptr::eq(o, plate) && o.class != BOLT && near(o)) {
                return Err(format!("a plate that hangs free at {lo} {hi}"));
            }
            // and takes up no room a member has
            for m in members.iter().filter(|m| near(m)) {
                let both = shared(&plate.solid, &m.solid);
                if both > 4e-6 {
                    return Err(format!("a plate at {lo} {hi} with {:.1} cm³ in a member", both * 1e6));
                }
            }
        }
        Ok(())
    });
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), catalogue().len(), wrong.join("\n"));
}

/// A member of `width` × `depth` from `a` to `b`.
fn timber(a: [f64; 3], b: [f64; 3], width: f64, depth: f64) -> Member {
    Member::of(&LinearDef { start: DVec3::from(a), end: DVec3::from(b), profile: ProfileDef::Rectangle { width, height: depth }, roll: 0.0, role: Default::default() }).unwrap()
}

/// What is left of member `k` of `members` after `made`.
fn left(made: &JoinResult, members: &[Member], k: usize) -> Solid {
    let mine: Vec<Solid> = made.removals.iter().filter(|(i, _)| *i == k).map(|(_, s)| s.clone()).collect();
    crate::join::finish(&members[k], None, None, &[], &mine).unwrap()
}

#[test]
fn a_rafter_is_notched_for_the_plate_it_lies_on_and_the_plate_stays_whole() {
    use bim_library::joint::entry;
    let plain = entry("timber.birdsmouth.plain").unwrap().joint;
    // a rafter at 45 degrees over a plate of 100 × 100: a corner of it, 30 mm deep, stands in it
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let o = 0.1 * s - 0.03 + 0.1;
    let rafter = |o: f64| timber([-s - o * s, 0.0, -s + o * s], [s - o * s, 0.0, s + o * s], 0.07, 0.2);
    let plate = timber([0.0, -1.0, 0.0], [0.0, 1.0, 0.0], 0.1, 0.1);
    let members = [plate.clone(), rafter(o)];
    let made = cuts(&plain, &members).unwrap();
    assert!(made.trims.is_empty() && made.parts.is_empty(), "the rafter runs on past the plate");
    // the notch is a triangle with a right angle: as deep as it is high, and as wide as the rafter
    let gone = 2.0 * 0.2 * 0.07 - left(&made, &members, 1).volume();
    assert!((gone - 0.03 * 0.03 * 0.07).abs() < 1e-9, "{gone}");
    assert!((left(&made, &members, 0).volume() - 0.1 * 0.1 * 2.0).abs() < 1e-9);
    assert!(shared(&left(&made, &members, 1), &left(&made, &members, 0)) < 1e-9);
    // at most a third of it, and there has to be something in each other
    assert_eq!(cuts(&plain, &[plate.clone(), rafter(o - 0.04)]).unwrap_err(), Refusal::BoltsDoNotFit);
    assert_eq!(cuts(&plain, &[plate.clone(), rafter(o + 0.04)]).unwrap_err(), Refusal::NotTouching);
    assert_eq!(cuts(&plain, &[plate.clone(), timber([0.0, -1.0, 0.1], [0.0, 1.0, 0.1], 0.07, 0.2)]).unwrap_err(), Refusal::Parallel);
    // the screw goes from the top of the rafter into the plate, square to the rafter
    let screwed = cuts(&entry("timber.birdsmouth.screwed").unwrap().joint, &members).unwrap();
    let [screw] = &screwed.parts[..] else { panic!("one screw") };
    let long = screw.solid.volume() / (std::f64::consts::PI * 0.004 * 0.004);
    // (it is drawn as a polygon, 3% smaller than its circle)
    assert!((long / (0.2 - 0.03 + 0.08) - 0.97).abs() < 0.01, "{long}");
}

#[test]
fn timbers_that_cross_are_each_halved_where_the_other_passes() {
    use bim_library::joint::{entry, Param};
    let plain = entry("timber.lap.tee").unwrap().joint.with(Param::Bolt, 0.0);
    let volume = |made: &JoinResult, members: &[Member], k: usize| left(made, members, k).volume();
    // at one height: both keep half
    let members = [timber([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.1, 0.2), timber([0.0, -1.0, 0.0], [0.0, 1.0, 0.0], 0.08, 0.2)];
    let made = cuts(&plain, &members).unwrap();
    assert!(made.trims.is_empty(), "both run on");
    let whole = [0.1 * 0.2 * 2.0, 0.08 * 0.2 * 2.0];
    for k in [0, 1] {
        assert!((whole[k] - volume(&made, &members, k) - 0.1 * 0.08 * 0.1).abs() < 1e-9, "{k}");
    }
    assert!(shared(&left(&made, &members, 0), &left(&made, &members, 1)) < 1e-9);
    // the second 120 mm higher: they share 80 mm, of which each gives 40
    let members = [members[0].clone(), timber([-0.5, -1.0, 0.12], [0.5, 1.0, 0.12], 0.08, 0.2)];
    let made = cuts(&plain, &members).unwrap();
    assert!(shared(&left(&made, &members, 0), &left(&made, &members, 1)) < 1e-9);
    let area = 0.1 * 0.08 / members[0].axes.z.cross(members[1].axes.z).length();
    assert!((whole[0] - volume(&made, &members, 0) - area * 0.04).abs() < 1e-9);
    // with its bolts through both
    let bolted = cuts(&entry("timber.lap.tee").unwrap().joint, &members).unwrap();
    assert_eq!(bolted.parts.iter().filter(|p| p.class == BOLT).count(), 2);
}
