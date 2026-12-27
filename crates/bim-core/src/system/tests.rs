use super::*;

fn system(length: f64, height: f64) -> SystemDef {
    SystemDef { start: DVec2::ZERO, end: DVec2::new(length, 0.0), base: 0.0, height, spacing: DVec2::new(1.5, 1.5), member: DVec2::new(0.05, 0.15), panel: 0.02, system_type: None, openings: Vec::new(), breaks: Vec::new(), outline: Vec::new(), division: None, pitch: 0.0, grid: None }
}

fn typed(length: f64, height: f64, id: &str) -> SystemDef {
    system(length, height).typed_from(&Library::starter(), id).unwrap()
}

fn of<'a>(parts: &'a [PartSolid], material: &str) -> Vec<&'a PartSolid> {
    parts.iter().filter(|p| p.material.as_deref() == Some(material)).collect()
}

#[test]
fn a_typed_curtain_wall_has_its_type_sizes_and_materials() {
    let s = typed(6.0, 3.6, "system.curtain-wall-aluminium-1500");
    assert_eq!((s.spacing, s.member, s.panel), (DVec2::new(1.5, 1.8), DVec2::new(0.05, 0.15), 0.024));
    let parts = parts(&s).unwrap();
    // 5 mullions, 4 bays of 3 transoms, 8 panes
    assert_eq!((of(&parts, "aluminium").len(), of(&parts, "glass").len()), (5 + 4 * 3, 8));
    assert!(parts.iter().all(|p| p.class == if p.material.as_deref() == Some("glass") { "IfcPlate" } else { "IfcMember" }));
    // an untyped system has no materials
    assert!(super::parts(&system(6.0, 3.0)).unwrap().iter().all(|p| p.material.is_none()));
}

#[test]
fn a_running_bond_shifts_every_second_row_half_a_brick() {
    // 2.2 m by 0.625 m: ten bays of 220 mm and ten courses of 62.5 mm
    let s = typed(2.2, 0.625, "system.masonry-waal-stretcher");
    let parts = parts(&s).unwrap();
    let bricks = of(&parts, "brick");
    // ten bricks in a course on the grid, nine and two halves in a shifted one
    assert_eq!(bricks.len(), 5 * 10 + 5 * 11);
    let (w, row, l) = (0.01, 0.0625, 2.2);
    let volume: f64 = bricks.iter().map(|b| b.solid.volume()).sum();
    let expected = 0.1 * (row - w) * (5.0 * (l - 10.0 * w) + 5.0 * (l - 11.0 * w));
    assert!((volume - expected).abs() < 1e-9, "{volume} vs {expected}");
    // the second course starts with half a brick
    let first = |course: usize| {
        let v = course as f64 * row + w / 2.0;
        let mut row: Vec<_> = bricks.iter().map(|b| b.solid.bounds()).filter(|(lo, _)| (lo.z - v).abs() < 1e-9).collect();
        row.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
        row[0].1.x - row[0].0.x
    };
    assert!((first(0) - (0.22 - w)).abs() < 1e-9 && (first(1) - (0.11 - w)).abs() < 1e-9, "{} {}", first(0), first(1));
    // the mortar: two edges, eleven bed joints, and the head joints of each course
    assert_eq!(of(&parts, "mortar").len(), 2 + 11 + 5 * 9 + 5 * 10);
}

/// The bounds of the parts of `material` on a face along +x, as (along, up) rectangles, sorted.
fn rects(parts: &[PartSolid], material: &str) -> Vec<[f64; 4]> {
    let mut r: Vec<[f64; 4]> = of(parts, material).iter().map(|p| p.solid.bounds()).map(|(lo, hi)| [lo.x, lo.z, hi.x, hi.z]).collect();
    r.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    r
}

/// The frame's own members (as deep as its studs) of a timber frame `depth` deep.
fn frame(parts: &[PartSolid], depth: f64) -> Vec<[f64; 4]> {
    let deep: Vec<PartSolid> = parts.iter().filter(|p| p.material.as_deref() == Some("timber")).filter(|p| { let (lo, hi) = p.solid.bounds(); (hi.y - lo.y - depth).abs() < 1e-9 }).cloned().collect();
    rects(&deep, "timber")
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

#[test]
fn a_top_plate_can_stand_between_the_end_studs() {
    let (w, d) = (0.038, 0.14);
    let between = reframed(typed(2.5, 2.7, "system.timber-frame-140"), Framing::between_studs);
    let members = frame(&parts(&between).unwrap(), d);
    let has = |r: [f64; 4]| members.iter().filter(|m| near(**m, r)).count() == 1;
    // the bottom plate runs through under the studs; the end studs run up to the head and the
    // top plate lies between them
    assert!(has([0.0, 0.0, 2.5, w]) && has([w, 2.7 - w, 2.5 - w, 2.7]), "{members:?}");
    assert!(has([0.0, w, w, 2.7]) && has([2.5 - w, w, 2.5, 2.7]), "{members:?}");
    // as much timber as with both plates through, in as many pieces
    let through = frame(&parts(&typed(2.5, 2.7, "system.timber-frame-140")).unwrap(), d);
    let area = |m: &[[f64; 4]]| m.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum::<f64>();
    assert!(through.len() == members.len() && (area(&through) - area(&members)).abs() < 1e-9);
    assert!(through.iter().any(|r| near(*r, [0.0, 2.7 - w, 2.5, 2.7])));
}

#[test]
fn a_timber_frame_has_plates_through_and_studs_from_its_start() {
    // 2.5 m by 2.7 m at 600: studs at either end and at 600, 1200, 1800 and 2400, the last
    // against the end stud
    let (w, d) = (0.038, 0.14);
    let parts = parts(&typed(2.5, 2.7, "system.timber-frame-140")).unwrap();
    let members = frame(&parts, d);
    let plates: Vec<_> = members.iter().filter(|r| (r[2] - r[0] - 2.5).abs() < 1e-9).collect();
    assert_eq!(plates.len(), 2, "a bottom and a top plate through the length");
    assert!(near(*plates[0], [0.0, 0.0, 2.5, w]) && near(*plates[1], [0.0, 2.7 - w, 2.5, 2.7]), "{plates:?}");
    let studs: Vec<f64> = members.iter().filter(|r| (r[3] - r[1] - (2.7 - 2.0 * w)).abs() < 1e-9).map(|r| (r[0] + r[2]) / 2.0).collect();
    let expected = [w / 2.0, 0.6, 1.2, 1.8, 2.4 - (2.4 + w / 2.0 - (2.5 - w)).max(0.0), 2.5 - w / 2.0];
    assert_eq!(studs.len(), expected.len(), "{studs:?}");
    assert!(studs.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-9), "{studs:?}");
    // no noggins under 3 m; the mineral wool fills the bays between the studs, the frame's depth
    assert_eq!(members.len(), 2 + 6);
    let wool: Vec<_> = parts.iter().filter(|p| p.material.as_deref() == Some("mineral-wool") && { let (lo, hi) = p.solid.bounds(); (hi.y - lo.y - d).abs() < 1e-9 }).collect();
    assert_eq!(wool.len(), 5);
    let volume: f64 = wool.iter().map(|p| p.solid.volume()).sum();
    assert!((volume - (2.5 - 6.0 * w) * (2.7 - 2.0 * w) * d).abs() < 1e-9, "{volume}");
    // the frame lies inside the face
    let (lo, hi) = members.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), r| ([lo[0].min(r[0]), lo[1].min(r[1])], [hi[0].max(r[2]), hi[1].max(r[3])]));
    assert!(near([lo[0], lo[1], hi[0], hi[1]], [0.0, 0.0, 2.5, 2.7]));
}

#[test]
fn a_timber_frame_carries_every_seam_of_its_boards() {
    // 5 m by 3.4 m: boards 1200×3000 from the start, the last ones cut; noggins at 3 m
    let (w, d) = (0.038, 0.14);
    let parts = parts(&typed(5.0, 3.4, "system.timber-frame-140")).unwrap();
    let members = frame(&parts, d);
    for material in ["plywood", "gypsum-board"] {
        let boards = rects(&parts, material);
        assert_eq!(boards.len(), 5 * 2, "{material}: five columns of a whole board and a cut one");
        assert!(near(boards[0], [0.0, 0.0, 1.2, 3.0]) && near(boards[1], [0.0, 3.0, 1.2, 3.4]) && near(boards[9], [4.8, 3.0, 5.0, 3.4]), "{boards:?}");
        let area: f64 = boards.iter().map(|b| (b[2] - b[0]) * (b[3] - b[1])).sum();
        assert!((area - 5.0 * 3.4).abs() < 1e-9);
        // every seam inside the face has a member of the frame behind it
        for b in &boards {
            for (u, v) in [(b[0], (b[1] + b[3]) / 2.0), (b[2], (b[1] + b[3]) / 2.0), ((b[0] + b[2]) / 2.0, b[1]), ((b[0] + b[2]) / 2.0, b[3])] {
                let inside = u > 1e-9 && u < 5.0 - 1e-9 && v > 1e-9 && v < 3.4 - 1e-9;
                let carried = members.iter().any(|m| m[0] - 1e-9 <= u && u <= m[2] + 1e-9 && m[1] - 1e-9 <= v && v <= m[3] + 1e-9);
                assert!(!inside || carried, "{material}: seam at {u} {v} without timber behind it");
            }
        }
    }
    // a noggin row at 3 m between every pair of studs; the battens of the service zone too
    let noggins: Vec<_> = members.iter().filter(|r| (r[1] - (3.0 - w / 2.0)).abs() < 1e-9).collect();
    assert_eq!(noggins.len(), rects(&parts, "timber").iter().filter(|r| (r[1] - (3.0 - w / 2.0)).abs() < 1e-9).count());
    assert_eq!(noggins.len(), 9, "{noggins:?}");
    let battens = rects(&parts, "timber").into_iter().filter(|r| (r[1] - (3.0 - 0.0225)).abs() < 1e-9).count();
    assert_eq!(battens, 9);
    // the membranes in courses of 1.5 m, the last cut
    let first: Vec<f64> = rects(&parts, "breather-membrane").iter().filter(|r| r[0].abs() < 1e-9).map(|r| ((r[3] - r[1]) * 1e6).round() / 1e6).collect();
    assert_eq!(first, [1.5, 1.5, 0.4]);
}

#[test]
fn a_timber_frame_has_its_layers_through_its_depth() {
    // along +x the exterior is to the right, at -y: the breather membrane there, then the
    // frame, plywood, the vapour control layer, the service zone and gypsum board inside
    let parts = parts(&typed(2.4, 2.7, "system.timber-frame-140")).unwrap();
    let across = |material: &str| {
        of(&parts, material).iter().map(|p| p.solid.bounds()).fold((f64::MAX, f64::MIN), |(lo, hi), (a, b)| (lo.min(a.y), hi.max(b.y)))
    };
    let near = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 1e-9 && (b - d).abs() < 1e-9;
    assert!(near(across("breather-membrane"), (-0.0705, -0.07)), "{:?}", across("breather-membrane"));
    assert!(near(across("plywood"), (0.07, 0.088)), "{:?}", across("plywood"));
    assert!(near(across("vapour-control-membrane"), (0.088, 0.0882)));
    assert!(near(across("gypsum-board"), (0.1332, 0.1457)), "{:?}", across("gypsum-board"));
    assert!(near(across("timber"), (-0.07, 0.1332)), "the studs and the service battens");
    // the boards of 1200 edge to edge; the battens framed as the studs: bottom and top, and at
    // the studs' centres
    assert_eq!((of(&parts, "plywood").len(), of(&parts, "gypsum-board").len()), (2, 2));
    assert_eq!(of(&parts, "timber").len(), 2 * (2 + 5));
    // an interior frame has gypsum board on either face and nothing else
    let inner = super::parts(&typed(2.4, 2.7, "system.timber-frame-internal-89")).unwrap();
    let materials: std::collections::BTreeSet<_> = inner.iter().filter_map(|p| p.material.as_deref()).collect();
    assert_eq!(materials.into_iter().collect::<Vec<_>>(), ["gypsum-board", "mineral-wool", "timber"]);
}

/// Timber frame `id`, `length` by `height`, with `openings`.
fn opened(length: f64, height: f64, id: &str, openings: Vec<Opening>) -> SystemDef {
    SystemDef { openings, ..typed(length, height, id) }
}

/// Whether every seam of the boards of `material`, inside the face and off the openings' edges,
/// has a member of the frame behind it.
fn seams_carried(parts: &[PartSolid], material: &str, members: &[[f64; 4]], size: [f64; 2], openings: &[Opening]) -> Result<(), String> {
    let on_opening = |u: f64, v: f64| {
        openings.iter().any(|o| {
            let (a, b, s, t) = (o.along, o.along + o.width, o.sill, o.sill + o.height);
            let within = |x: f64, lo: f64, hi: f64| x >= lo - 1e-9 && x <= hi + 1e-9;
            ((u - a).abs() < 1e-9 || (u - b).abs() < 1e-9) && within(v, s, t) || ((v - s).abs() < 1e-9 || (v - t).abs() < 1e-9) && within(u, a, b)
        })
    };
    for b in rects(parts, material) {
        for (u, v) in [(b[0], (b[1] + b[3]) / 2.0), (b[2], (b[1] + b[3]) / 2.0), ((b[0] + b[2]) / 2.0, b[1]), ((b[0] + b[2]) / 2.0, b[3])] {
            let inside = u > 1e-9 && u < size[0] - 1e-9 && v > 1e-9 && v < size[1] - 1e-9;
            let carried = members.iter().any(|m| m[0] - 1e-9 <= u && u <= m[2] + 1e-9 && m[1] - 1e-9 <= v && v <= m[3] + 1e-9);
            if inside && !on_opening(u, v) && !carried {
                return Err(format!("{material}: seam at {u} {v} without timber behind it"));
            }
        }
    }
    Ok(())
}

#[test]
fn a_window_in_a_timber_frame_is_framed() {
    // 3.6 m by 2.7 m, a window 1.2 by 1.2 from 1.2 along at a sill of 0.9
    let (w, d, header) = (0.038, 0.14, 0.2);
    let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let parts = parts(&opened(3.3, 2.7, "system.timber-frame-140", vec![window])).unwrap();
    let members = frame(&parts, d);
    let has = |r: [f64; 4]| members.iter().any(|m| near(*m, r));
    // king studs plate to plate, trimmers up to the header, which lies on them
    assert!(has([1.2 - 2.0 * w, w, 1.2 - w, 2.7 - w]) && has([2.4 + w, w, 2.4 + 2.0 * w, 2.7 - w]), "king studs");
    assert!(has([1.2 - w, w, 1.2, 2.1]) && has([2.4, w, 2.4 + w, 2.1]), "trimmers");
    assert!(has([1.2 - w, 2.1, 2.4 + w, 2.1 + header]), "the header over the trimmers");
    assert!(has([1.2, 0.9 - w, 2.4, 0.9]), "the sill between the trimmers");
    // cripples over the trimmers and at the bay's centres between them, above the header, and
    // at 1800 below the sill (the trimmers carry 1200 and 2400 there)
    assert!(has([1.2 - w, 2.1 + header, 1.2, 2.7 - w]) && has([2.4, 2.1 + header, 2.4 + w, 2.7 - w]), "over the trimmers");
    assert!(has([1.8 - w / 2.0, 2.1 + header, 1.8 + w / 2.0, 2.7 - w]), "between them");
    assert!(has([1.8 - w / 2.0, w, 1.8 + w / 2.0, 0.9 - w]), "below the sill");
    assert_eq!(members.len(), 2 + 2 + 4 + 2 + 2 + 3 + 1, "plates, end studs, kings and trimmers, header and sill, studs at 600 and 3000, cripples");
    // the frame, its cells and the opening fill the face: nothing overlaps, nothing is missing
    let wool: Vec<[f64; 4]> = parts.iter().filter(|p| p.material.as_deref() == Some("mineral-wool") && { let (lo, hi) = p.solid.bounds(); (hi.y - lo.y - d).abs() < 1e-9 }).map(|p| { let (lo, hi) = p.solid.bounds(); [lo.x, lo.z, hi.x, hi.z] }).collect();
    let area = |rs: &[[f64; 4]]| rs.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum::<f64>();
    assert!((area(&members) + area(&wool) + 1.2 * 1.2 - 3.3 * 2.7).abs() < 1e-9, "{} {}", area(&members), area(&wool));
    // the boards are cut around the window and every seam has timber behind it
    for material in ["plywood", "gypsum-board", "breather-membrane"] {
        assert!((area(&rects(&parts, material)) - (3.3 * 2.7 - 1.2 * 1.2)).abs() < 1e-9, "{material}");
        assert!(rects(&parts, material).iter().all(|r| r[2] <= 1.2 + 1e-9 || r[0] >= 2.4 - 1e-9 || r[3] <= 0.9 + 1e-9 || r[1] >= 2.1 - 1e-9), "{material} in the window");
    }
    seams_carried(&parts, "plywood", &members, [3.3, 2.7], &[window]).unwrap();
    assert_eq!(rects(&parts, "plywood").len(), 4, "a whole board either side, one below and one above the window");
}

#[test]
fn the_bottom_plate_runs_through_under_a_door_that_has_no_sill() {
    let (w, d) = (0.038, 0.14);
    let door = Opening { along: 0.6, sill: 0.0, width: 0.9, height: 2.1, framing: None };
    let parts = parts(&opened(3.0, 2.7, "system.timber-frame-140", vec![door])).unwrap();
    let members = frame(&parts, d);
    let bottom: Vec<_> = members.iter().filter(|r| r[1].abs() < 1e-9).collect();
    assert!(bottom.len() == 1 && near(*bottom[0], [0.0, 0.0, 3.0, w]), "{bottom:?}");
    // nothing else of any layer in the door
    for p in parts.iter().filter(|p| p.solid.bounds().1.z > w + 1e-9) {
        let (lo, hi) = p.solid.bounds();
        let apart = hi.x <= 0.6 + 1e-9 || lo.x >= 1.5 - 1e-9 || lo.z >= 2.1 - 1e-9;
        assert!(apart, "{:?} {lo} {hi}", p.material);
    }
    seams_carried(&parts, "gypsum-board", &members, [3.0, 2.7], &[door]).unwrap();
}

#[test]
fn openings_that_do_not_fit_a_frame_are_refused() {
    let frame = |openings: Vec<Opening>| parts(&opened(3.6, 2.7, "system.timber-frame-140", openings)).map(|p| p.len());
    let window = |along: f64, sill: f64, width: f64, height: f64| Opening { along, sill, width, height, framing: None };
    assert_eq!(frame(vec![window(0.05, 0.9, 1.0, 1.2)]), Err(Refusal::OpeningOutside), "no room for its king stud");
    assert_eq!(frame(vec![window(1.0, 0.9, 1.0, 1.7)]), Err(Refusal::OpeningOutside), "its header through the top plate");
    assert_eq!(frame(vec![window(1.0, 0.03, 1.0, 1.2)]), Err(Refusal::OpeningOutside), "its sill in the bottom plate");
    assert_eq!(frame(vec![window(0.5, 0.9, 1.0, 1.2), window(1.6, 0.9, 1.0, 1.2)]), Err(Refusal::OpeningsOverlap), "their king studs in one another");
    assert_eq!(frame(vec![window(1.0, 0.9, 0.0, 1.2)]), Err(Refusal::NotPositive));
    // two openings with their king studs side by side are framed; the service zone frames them
    // too, with its battens 45 wide, so they are as far apart as its framing needs
    assert!(frame(vec![window(0.5, 0.9, 1.0, 1.2), window(1.5 + 4.0 * 0.045, 0.9, 1.0, 1.2)]).is_ok());
    // a curtain wall (not framed) is cut where an opening lies
    let curtain = SystemDef { openings: vec![window(1.0, 0.9, 1.0, 1.2)], ..system(3.6, 2.7) };
    assert!(parts(&curtain).is_ok());
}

#[test]
fn walls_of_several_leaves_and_a_floor_of_joists_are_made_leaf_by_leaf() {
    let window = Opening { along: 1.5, sill: 0.9, width: 1.0, height: 1.2, framing: None };
    let wall = |id: &str, openings: Vec<Opening>| SystemDef { openings, ..system(4.4, 2.5) }.typed_from(&Library::starter(), id).unwrap();
    let count = |made: &[PartSolid], class: &str, material: &str| made.iter().filter(|p| p.class == class && p.material.as_deref() == Some(material)).count();
    // a cavity wall: elements inside, wool boards, bricks outside, each leaf where it lies
    // across the wall; a window is cut through all of them, a lintel over it in either leaf
    let made = parts(&wall("system.cavity-wall-120", vec![window])).unwrap();
    assert!(count(&made, "IfcPlate", "sand-lime") > 10 && count(&made, "IfcPlate", "mineral-wool") > 10 && count(&made, "IfcPlate", "brick") > 600);
    assert_eq!(count(&made, "IfcBeam", "concrete"), 2);
    // (the wall runs along x: across it is y, the outside to the right of its line)
    let across = |material: &str| made.iter().filter(|p| p.material.as_deref() == Some(material)).flat_map(|p| p.solid.positions.iter().map(|q| q.y.abs())).fold((f64::INFINITY, 0.0_f64), |(lo, hi), y| (lo.min(y), hi.max(y)));
    let (wool, brick) = (across("mineral-wool"), across("brick"));
    assert!((wool.0 - 0.05).abs() < 1e-6 && (wool.1 - 0.17).abs() < 1e-6 && (brick.0 - 0.21).abs() < 1e-6 && (brick.1 - 0.31).abs() < 1e-6, "{wool:?} {brick:?}");
    for p in &made {
        let inside = p.solid.positions.iter().all(|q| q.x > 1.5 + 1e-6 && q.x < 2.5 - 1e-6 && q.z > 0.9 + 1e-6 && q.z < 2.1 - 1e-6);
        assert!(!inside, "a part of {:?} in the window", p.material);
    }
    // a timber frame behind brickwork: the window framed in the frame, cut in the bricks
    // with a lintel over it
    let made = parts(&wall("system.timber-frame-140-brick", vec![window])).unwrap();
    assert!(count(&made, "IfcMember", "timber") > 10 && count(&made, "IfcPlate", "brick") > 600);
    assert_eq!(count(&made, "IfcBeam", "concrete"), 1);
    // a floor of joists: joists at 400 over 4.4 m, plywood on them, gypsum board under them
    let generic = SystemDef { start: DVec2::ZERO, end: DVec2::new(4.4, 0.0), base: 3.0, height: 4.8, ..system(4.4, 4.8) };
    let floor = generic.laid(Library::starter().system_type("system.timber-floor-220").unwrap()).unwrap();
    let made = parts(&floor).unwrap();
    let joists = made.iter().filter(|p| p.class == "IfcMember" && p.material.as_deref() == Some("timber")).filter(|p| { let (lo, hi) = p.solid.bounds(); hi.y - lo.y > 4.0 }).count();
    assert_eq!(joists, 12);
    assert!(count(&made, "IfcPlate", "plywood") >= 8 && count(&made, "IfcPlate", "gypsum-board") >= 4);
    let (top, bottom) = made.iter().map(|p| p.solid.bounds()).fold((f64::NEG_INFINITY, f64::INFINITY), |(t, b), (lo, hi)| (t.max(hi.z), b.min(lo.z)));
    assert!((top - bottom - (0.018 + 0.22 + 0.0125)).abs() < 1e-6, "{top} {bottom}");
}

#[test]
fn brickwork_is_laid_in_its_bond_and_cut_where_an_opening_lies() {
    let wall = |id: &str, openings: Vec<Opening>| SystemDef { openings, ..system(4.4, 2.5) }.typed_from(&Library::starter(), id).unwrap();
    let bricks = |s: &SystemDef| parts(s).unwrap().into_iter().filter(|p| p.class == "IfcPlate").collect::<Vec<_>>();
    let long = |p: &PartSolid| {
        let (lo, hi) = p.solid.positions.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| (lo.min(q.x), hi.max(q.x)));
        ((hi - lo) * 1000.0).round() as i64
    };
    // stretchers 210 long in a stretcher bond; headers 100 long in every second row of an
    // English bond, and beside every stretcher of a Flemish one
    let count = |id: &str, length: i64| bricks(&wall(id, Vec::new())).iter().filter(|p| long(p) == length).count();
    let (stretchers, headers) = (count("system.masonry-waal-stretcher", 210), count("system.masonry-waal-stretcher", 100));
    assert!(stretchers > 700 && headers < 60, "{stretchers} {headers}");
    assert!(count("system.masonry-waal-english", 100) > 700 && count("system.masonry-waal-english", 210) > 350);
    assert!(count("system.masonry-waal-cross", 100) > 700);
    let (s, h) = (count("system.masonry-waal-flemish", 210), count("system.masonry-waal-flemish", 100));
    assert!(s > 450 && h > 450 && (s as i64 - h as i64).abs() < 60, "{s} {h}");
    assert!(count("system.masonry-waal-quarter", 210) > 700);
    // a window of 1.0 by 1.2 in it: no brick and no joint reaches into it, and the wall is
    // less by the window
    for id in ["system.masonry-waal-stretcher", "system.masonry-waal-english", "system.masonry-waal-flemish", "system.sand-lime-elements-100"] {
        let (whole, open) = (wall(id, Vec::new()), wall(id, vec![Opening { along: 1.5, sill: 0.9, width: 1.0, height: 1.2, framing: None }]));
        let made = parts(&open).unwrap();
        for p in &made {
            let c = p.solid.positions.iter().fold(DVec3::ZERO, |sum, q| sum + *q) / p.solid.positions.len() as f64;
            let inside = p.solid.positions.iter().all(|q| q.x > 1.5 + 1e-6 && q.x < 2.5 - 1e-6 && q.z > 0.9 + 1e-6 && q.z < 2.1 - 1e-6);
            assert!(!inside, "{id}: a part in the window at {c}");
        }
        // over it a concrete lintel bearing 100 either side, and no brick or joint where it
        // lies: in brickwork two courses high less half a joint, in sand-lime elements 100
        // high, the elements over it cut to fit on it
        let lintels: Vec<&PartSolid> = made.iter().filter(|p| p.class == "IfcBeam").collect();
        assert_eq!(lintels.len(), 1, "{id}");
        let top = if id.contains("waal") { 2.22 } else { 2.2 };
        for l in &lintels {
            let (lo, hi) = l.solid.bounds();
            assert!(l.material.as_deref() == Some("concrete") && (lo.x - 1.4).abs() < 1e-6 && (hi.x - 2.6).abs() < 1e-6 && (lo.z - 2.1).abs() < 1e-6 && (hi.z - top).abs() < 1e-6, "{id}: {lo} {hi}");
            for p in made.iter().filter(|p| p.class != "IfcBeam") {
                let within = p.solid.positions.iter().all(|q| q.x > 1.4 + 1e-6 && q.x < 2.6 - 1e-6 && q.z > 2.1 + 1e-6 && q.z < top - 1e-6);
                assert!(!within, "{id}: a part in the lintel");
            }
        }
        let volume = |s: &SystemDef| parts(s).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
        let thick = open.panel.max(open.member.y);
        let less = volume(&whole) - volume(&open);
        assert!(less > 0.8 * 1.0 * 1.2 * thick.min(open.panel) && less < 1.1 * 1.0 * 1.2 * thick, "{id}: {less}");
    }
}

/// `s` with the framing of its own face changed by `change`.
fn reframed(mut s: SystemDef, change: impl Fn(Framing) -> Framing) -> SystemDef {
    let t = s.system_type.as_mut().unwrap();
    t.framing = t.framing.map(change);
    s
}

fn nominal_header(s: &SystemDef) -> f64 {
    s.system_type.as_ref().unwrap().framing.unwrap().header
}

#[test]
fn a_wider_opening_gets_the_header_of_its_width() {
    let (w, d) = (0.038, 0.14);
    let narrow = Opening { along: 0.6, sill: 0.9, width: 0.9, height: 1.2, framing: None };
    let wide = Opening { along: 2.1, sill: 0.9, width: 2.1, height: 1.2, framing: None };
    let s = reframed(opened(4.8, 2.7, "system.timber-frame-140", vec![narrow, wide]), |f| f.with_unit(6.0).with_wide(&[(1.5, 0.3), (3.0, 0.4)]));
    let nominal = nominal_header(&s);
    let members = frame(&parts(&s).unwrap(), d);
    let has = |r: [f64; 4]| members.iter().any(|m| near(*m, r));
    assert!(has([0.6 - w, 2.1, 1.5 + w, 2.1 + nominal]), "the nominal header over the narrow one");
    assert!(has([2.1 - w, 2.1, 4.2 + w, 2.4]), "300 over the one wider than 1500");
    assert!(has([2.1 - w, 2.4, 2.1, 2.7 - w]), "the cripple over the trimmer starts on the higher header");
    // a header that does not fit under the top plate refuses the frame
    let high = reframed(s.clone(), |f| f.with_wide(&[(1.5, 0.7)]));
    assert_eq!(parts(&high).unwrap_err(), Refusal::OpeningOutside);
}

#[test]
fn a_frame_stands_clear_of_its_openings_by_its_clearance() {
    use bim_library::system::Clearance;
    let (w, d) = (0.038, 0.14);
    let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let clear = Clearance { sides: 0.01, top: 0.015, bottom: 0.005 };
    let s = reframed(opened(3.3, 2.7, "system.timber-frame-140", vec![window]), |f| f.with_clearance(clear));
    let header = nominal_header(&s);
    let made = parts(&s).unwrap();
    let members = frame(&made, d);
    let has = |r: [f64; 4]| members.iter().any(|m| near(*m, r));
    assert!(has([1.19 - w, w, 1.19, 2.115]) && has([2.41, w, 2.41 + w, 2.115]), "trimmers 10 clear of the sides");
    assert!(has([1.19 - w, 2.115, 2.41 + w, 2.115 + header]), "the header 15 over it");
    assert!(has([1.19, 0.895 - w, 2.41, 0.895]), "the sill 5 under it");
    // the boards are cut to the framed opening
    let boards = rects(&made, "plywood");
    assert!(boards.iter().all(|r| r[2] <= 1.19 + 1e-9 || r[0] >= 2.41 - 1e-9 || r[3] <= 0.895 + 1e-9 || r[1] >= 2.115 - 1e-9), "{boards:?}");
    // a door keeps its foot, and the bottom plate runs through under it
    let door = Opening { along: 1.2, sill: 0.0, width: 0.93, height: 2.1, framing: None };
    let s = reframed(opened(3.3, 2.7, "system.timber-frame-140", vec![door]), |f| f.with_clearance(clear));
    let members = frame(&parts(&s).unwrap(), d);
    let bottom: Vec<_> = members.iter().filter(|r| r[1].abs() < 1e-9).collect();
    assert!(bottom.len() == 1 && near(*bottom[0], [0.0, 0.0, 3.3, 0.038]), "{bottom:?}");
}

#[test]
fn studs_are_counted_from_the_start_the_end_or_the_middle() {
    let (w, d) = (0.038, 0.14);
    let stud = |u: f64| [u - w / 2.0, w, u + w / 2.0, 2.7 - w];
    for (from, at, not_at) in [(StudStart::Start, [0.6, 1.2, 2.4], 0.9), (StudStart::End, [0.3, 0.9, 2.7], 0.6), (StudStart::Centre, [0.45, 1.65, 2.85], 0.6)] {
        let s = reframed(typed(3.3, 2.7, "system.timber-frame-140"), |f| f.with_studs(from));
        let made = parts(&s).unwrap();
        let members = frame(&made, d);
        let has = |r: [f64; 4]| members.iter().any(|m| near(*m, r));
        assert!(at.iter().all(|&u| has(stud(u))), "{from:?}: {members:?}");
        assert!(!has(stud(not_at)), "{from:?}: no stud at {not_at}");
        // the boards follow: every seam still has timber behind it
        seams_carried(&made, "plywood", &members, [3.3, 2.7], &[]).unwrap_or_else(|e| panic!("{from:?}: {e}"));
    }
}

#[test]
fn an_opening_can_have_a_framing_of_its_own() {
    use crate::element::OpeningFraming;
    let (w, d) = (0.038, 0.14);
    let own = OpeningFraming { header: Some(0.3), kings: Some(2), trimmers: Some(2), round: false };
    let special = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: Some(own) };
    let plain = Opening { along: 3.6, sill: 0.9, width: 0.6, height: 1.2, framing: None };
    let s = reframed(opened(4.8, 2.7, "system.timber-frame-140", vec![special, plain]), |f| f.with_unit(6.0));
    let nominal = nominal_header(&s);
    let members = frame(&parts(&s).unwrap(), d);
    let has = |r: [f64; 4]| members.iter().any(|m| near(*m, r));
    // two trimmers and two king studs either side, the header on both trimmers
    for k in 0..2 {
        let out = f64::from(k) * w;
        assert!(has([1.2 - out - w, w, 1.2 - out, 2.1]) && has([2.4 + out, w, 2.4 + out + w, 2.1]), "trimmer {k}");
        assert!(has([1.2 - out - 3.0 * w, w, 1.2 - out - 2.0 * w, 2.7 - w]) && has([2.4 + out + 2.0 * w, w, 2.4 + out + 3.0 * w, 2.7 - w]), "king stud {k}");
    }
    assert!(has([1.2 - 2.0 * w, 2.1, 2.4 + 2.0 * w, 2.4]), "its own header, 300 high, over both trimmers");
    // the other opening is framed as the type frames openings
    assert!(has([3.6 - w, 2.1, 4.2 + w, 2.1 + nominal]) && has([3.6 - 2.0 * w, w, 3.6 - w, 2.7 - w]));
    // doubled studs need their room: too near the frame's end it is refused
    let near_end = Opening { along: 0.15, ..special };
    assert_eq!(parts(&opened(4.8, 2.7, "system.timber-frame-140", vec![near_end])).unwrap_err(), Refusal::OpeningOutside);
}

#[test]
fn prefab_units_take_the_preferred_lengths_and_the_joints_asked_for() {
    let near_all = |got: &[f64], want: &[f64]| got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9);
    let ranked = |length: f64| reframed(typed(length, 2.7, "system.timber-frame-140"), |f| f.with_unit(4.2).with_lengths(&[3.6, 2.4], 1.2));
    // the first preferred length as often as it fits, the last unit what is left
    assert!(near_all(&units(&ranked(9.0)).unwrap(), &[3.6, 3.6, 1.8]), "{:?}", units(&ranked(9.0)));
    assert!(near_all(&units(&ranked(7.8)).unwrap(), &[3.6, 4.2]), "{:?}", units(&ranked(7.8)));
    // 8 m: a second 3600 would leave 800, under the shortest; the next length does fit
    assert!(near_all(&units(&ranked(8.0)).unwrap(), &[3.6, 2.4, 2.0]), "{:?}", units(&ranked(8.0)));
    // a joint asked for comes first, and the type splits what lies beside it
    let asked = SystemDef { breaks: vec![3.0], ..typed(7.2, 2.7, "system.timber-frame-140") };
    let lengths = units(&asked).unwrap();
    let longest = asked.system_type.as_ref().unwrap().framing.unwrap().unit.unwrap();
    assert!((lengths[0] - 3.0).abs() < 1e-9 && lengths.iter().all(|u| *u <= longest + 1e-9) && (lengths.iter().sum::<f64>() - 7.2).abs() < 1e-9, "{lengths:?}");
    // each unit has its own plates and end studs there
    let (w, d) = (0.038, 0.14);
    let members = frame(&parts(&asked).unwrap(), d);
    assert!(members.iter().any(|m| near(*m, [3.0 - w, w, 3.0, 2.7 - w])) && members.iter().any(|m| near(*m, [3.0, w, 3.0 + w, 2.7 - w])), "end studs either side of the joint asked for");
    // also in a frame its type makes in one piece
    let whole = SystemDef { breaks: vec![3.0], ..typed(7.2, 2.7, "system.timber-frame-internal-89") };
    assert!(near_all(&units(&whole).unwrap(), &[3.0, 4.2]), "{:?}", units(&whole));
    // a joint asked for in an opening's framing cannot be made
    let window = Opening { along: 2.7, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let through = SystemDef { breaks: vec![3.0], ..opened(7.2, 2.7, "system.timber-frame-140", vec![window]) };
    assert_eq!(units(&through).unwrap_err(), Refusal::NoUnitJoint);
}

#[test]
fn a_steel_frame_has_c_studs_seated_in_u_tracks() {
    // 3.0 m by 2.7 m: C studs 50 by 150 of 1.5 mm sheet with lips of 15, in tracks
    let (w, d, t, lip) = (0.05, 0.15, 0.0015, 0.015);
    let made = parts(&typed(3.0, 2.7, "system.steel-frame-150")).unwrap();
    let steel = of(&made, "steel");
    // the tracks: a U as deep as the frame, the bottom one open upward
    let u_area = d * t + 2.0 * (w - t) * t;
    let tracks: Vec<_> = steel.iter().filter(|p| (p.solid.bounds().1.x - p.solid.bounds().0.x - 3.0).abs() < 1e-9).collect();
    assert_eq!(tracks.len(), 2);
    for p in &tracks {
        let (lo, hi) = p.solid.bounds();
        assert!((hi.y - lo.y - d).abs() < 1e-9 && (hi.z - lo.z - w).abs() < 1e-9, "{lo} {hi}");
        assert!((p.solid.volume() - u_area * 3.0).abs() < 1e-9, "{}", p.solid.volume());
    }
    // the studs: a C that fits between the tracks' flanges, from web to web
    let c_area = (d - 2.0 * t) * t + 2.0 * (w - t) * t + 2.0 * (lip - t) * t;
    let studs: Vec<_> = steel.iter().filter(|p| p.solid.bounds().1.z - p.solid.bounds().0.z > 2.0).collect();
    assert_eq!(studs.len(), 6, "at 0, 600 ... 2400 and the end");
    for p in &studs {
        let (lo, hi) = p.solid.bounds();
        assert!((lo.z - t).abs() < 1e-9 && (hi.z - (2.7 - t)).abs() < 1e-9, "seated: {lo} {hi}");
        assert!((hi.y - lo.y - (d - 2.0 * t)).abs() < 1e-9 && (hi.x - lo.x - w).abs() < 1e-9, "{lo} {hi}");
        assert!((p.solid.volume() - c_area * (2.7 - 2.0 * t)).abs() < 1e-9, "{}", p.solid.volume());
    }
    // a window: the trimmers end in the header, the cripples under the sill in the sill
    let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let made = parts(&opened(3.6, 2.7, "system.steel-frame-150", vec![window])).unwrap();
    let steel = of(&made, "steel");
    let tops: Vec<f64> = steel.iter().map(|p| p.solid.bounds()).filter(|(lo, hi)| hi.x - lo.x < 0.06 && hi.z - lo.z > 0.5).map(|(_, hi)| hi.z).collect();
    let ends_at = |z: f64| tops.iter().filter(|v| (**v - z).abs() < 1e-9).count();
    assert_eq!(ends_at(2.1 + w - t), 2, "the trimmers: {tops:?}");
    assert!(ends_at(0.9 - t) >= 1, "the cripples under the sill: {tops:?}");
    // a metal stud partition: C studs 50 by 75 of 0.6 mm sheet with lips of 6, in U tracks
    let (d, t, lip) = (0.075, 0.0006, 0.006);
    let made = parts(&typed(3.0, 2.7, "system.metal-stud-75-1")).unwrap();
    let steel = of(&made, "steel");
    let c_area = (d - 2.0 * t) * t + 2.0 * (w - t) * t + 2.0 * (lip - t) * t;
    let studs: Vec<_> = steel.iter().filter(|p| p.solid.bounds().1.z - p.solid.bounds().0.z > 2.0).collect();
    assert_eq!(studs.len(), 6);
    assert!(studs.iter().all(|p| (p.solid.volume() - c_area * (2.7 - 2.0 * t)).abs() < 1e-9), "{:?}", studs.iter().map(|p| p.solid.volume()).collect::<Vec<_>>());
    assert_eq!(steel.iter().filter(|p| (p.solid.volume() - (d * t + 2.0 * (w - t) * t) * 3.0).abs() < 1e-9).count(), 2, "the tracks");
    // the type's sheet stays with the system in its file
    let s = typed(3.0, 2.7, "system.steel-frame-150");
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains("\"gauge\""), "{text}");
    assert_eq!(serde_json::from_str::<SystemDef>(&text).unwrap(), s);
    assert!(!serde_json::to_string(&typed(3.0, 2.7, "system.timber-frame-140")).unwrap().contains("gauge"));
}

#[test]
fn a_clad_timber_frame_has_battens_and_weatherboards_outside_its_membrane() {
    let (depth, membrane, cavity, board) = (0.14, 0.0005, 0.022, 0.018);
    let window = Opening { along: 1.2, sill: 0.9, width: 1.2, height: 1.2, framing: None };
    let made = parts(&opened(3.3, 2.7, "system.timber-frame-140-clad", vec![window])).unwrap();
    // the cavity is no part
    assert!(of(&made, "air").is_empty());
    // the battens stand in the cavity, on the membrane: at the studs' centres, none of them a plate
    let out = depth / 2.0 + membrane;
    let battens: Vec<_> = of(&made, "timber").into_iter().map(|p| p.solid.bounds()).filter(|(lo, hi)| (lo.y.abs().min(hi.y.abs()) - out).abs() < 1e-9 && (lo.y.abs().max(hi.y.abs()) - out - cavity).abs() < 1e-9).collect();
    assert!(battens.len() >= 6, "{}", battens.len());
    assert!(!battens.iter().any(|(lo, hi)| hi.x - lo.x > 3.0), "no plate closes the cavity");
    assert!(battens.iter().filter(|(lo, hi)| (hi.z - lo.z - 2.7).abs() < 1e-9).count() >= 4, "battens over the whole height");
    // the weatherboards: courses of 130 on the battens, none across the window
    let boards: Vec<_> = of(&made, "timber-cladding").into_iter().map(|p| p.solid.bounds()).collect();
    assert!(boards.len() > 20, "{}", boards.len());
    for (lo, hi) in &boards {
        assert!(hi.z - lo.z <= 0.13 + 1e-9 && ((hi.y - lo.y) - board).abs() < 1e-9, "{lo} {hi}");
        let over_window = lo.x < 2.4 - 1e-9 && hi.x > 1.2 + 1e-9 && lo.z < 2.1 - 1e-9 && hi.z > 0.9 + 1e-9;
        assert!(!over_window, "{lo} {hi}");
    }
}

#[test]
fn a_long_timber_frame_is_made_in_prefab_units() {
    let (w, d) = (0.038, 0.14);
    // 7.2 m: three units of 2400, each with its own plates and end studs
    let s = typed(7.2, 2.7, "system.timber-frame-140");
    let lengths = units(&s).unwrap();
    assert!(lengths.len() == 3 && lengths.iter().all(|u| (u - 2.4).abs() < 1e-9), "{lengths:?}");
    let parts = parts(&s).unwrap();
    let members = frame(&parts, d);
    let bottom: Vec<_> = members.iter().filter(|r| r[1].abs() < 1e-9).collect();
    assert!(bottom.len() == 3 && near(*bottom[1], [2.4, 0.0, 4.8, w]), "{bottom:?}");
    for joint in [2.4, 4.8] {
        let has = |r: [f64; 4]| members.iter().any(|m| near(*m, r));
        assert!(has([joint - w, w, joint, 2.7 - w]) && has([joint, w, joint + w, 2.7 - w]), "end studs either side of {joint}");
        for material in ["plywood", "gypsum-board", "breather-membrane", "vapour-control-membrane"] {
            assert!(rects(&parts, material).iter().all(|r| r[2] <= joint + 1e-9 || r[0] >= joint - 1e-9), "{material} across {joint}");
        }
    }
    seams_carried(&parts, "plywood", &members, [7.2, 2.7], &[]).unwrap();
    // one unit when it is short enough, and an interior wall is made in one piece
    assert_eq!(units(&typed(3.3, 2.7, "system.timber-frame-140")).unwrap(), [3.3]);
    assert_eq!(units(&typed(7.2, 2.7, "system.timber-frame-internal-89")).unwrap(), [7.2]);
    // 5 m: as equal as the stud lines let them be
    let lengths = units(&typed(5.0, 2.7, "system.timber-frame-140")).unwrap();
    assert!((lengths[0] - 2.4).abs() < 1e-9 && (lengths[1] - 2.6).abs() < 1e-9, "{lengths:?}");
}

#[test]
fn prefab_joints_keep_clear_of_openings() {
    let w = 0.038;
    let window = |along: f64, sill: f64, width: f64, height: f64| Opening { along, sill, width, height, framing: None };
    for (length, openings) in [
        (10.0, vec![window(4.5, 0.9, 1.2, 1.2)]),
        // no stud line between these is clear: a joint right beside one of them
        (5.0, vec![window(0.5, 0.9, 1.2, 1.2), window(2.05, 0.0, 0.9, 2.1)]),
    ] {
        let s = opened(length, 2.7, "system.timber-frame-140", openings.clone());
        let lengths = units(&s).unwrap();
        assert!(lengths.iter().all(|u| *u <= 3.3 + 1e-9) && (lengths.iter().sum::<f64>() - length).abs() < 1e-9, "{lengths:?}");
        let mut at = 0.0;
        for u in &lengths[..lengths.len() - 1] {
            at += u;
            assert!(openings.iter().all(|o| at <= o.along - 3.0 * w + 1e-9 || at >= o.along + o.width + 3.0 * w - 1e-9), "{length}: a joint at {at} in an opening's framing");
        }
        assert!(parts(&s).is_ok());
    }
}

#[test]
fn a_frame_that_cannot_be_split_clear_of_its_openings_is_refused() {
    // a window 6 m wide in a 7 m frame leaves no joint that keeps the units under 3300
    let s = opened(7.0, 2.7, "system.timber-frame-140", vec![Opening { along: 0.5, sill: 0.9, width: 6.0, height: 1.2, framing: None }]);
    assert_eq!(parts(&s).map(|p| p.len()), Err(Refusal::NoUnitJoint));
    assert_eq!(units(&s), Err(Refusal::NoUnitJoint));
}

#[test]
fn a_board_is_cut_around_an_opening_into_rectangles() {
    let o = Opening { along: 1.0, sill: 0.5, width: 1.0, height: 1.0, framing: None };
    // beside it full height, then below and above it
    assert_eq!(around([0.0, 0.0, 3.0, 3.0], &[o]), vec![[0.0, 0.0, 1.0, 3.0], [2.0, 0.0, 3.0, 3.0], [1.0, 0.0, 2.0, 0.5], [1.0, 1.5, 2.0, 3.0]]);
    assert_eq!(around([2.0, 0.0, 3.0, 3.0], &[o]), vec![[2.0, 0.0, 3.0, 3.0]], "a board beside it is whole");
    assert!(around([1.0, 0.5, 2.0, 1.5], &[o]).is_empty(), "a board in it is gone");
    assert_eq!(split(vec![[0.0, 0.0, 3.0, 1.0]], &[1.0, 2.4]), vec![[0.0, 0.0, 1.0, 1.0], [1.0, 0.0, 2.4, 1.0], [2.4, 0.0, 3.0, 1.0]], "cut at the joints");
}

#[test]
fn a_frame_too_small_for_its_studs_is_refused() {
    assert_eq!(parts(&typed(0.07, 2.7, "system.timber-frame-140")).map(|p| p.len()), Err(Refusal::NotPositive), "no room for two end studs");
    assert_eq!(parts(&typed(2.4, 0.07, "system.timber-frame-140")).map(|p| p.len()), Err(Refusal::NotPositive), "no room between the plates");
    // a frame just wider than its end studs is two studs and two plates
    let narrow = parts(&typed(0.1, 2.7, "system.timber-frame-internal-89")).unwrap();
    assert_eq!(of(&narrow, "timber").len(), 4);
}

#[test]
fn a_line_on_an_edge_member_needs_none_and_one_that_would_overlap_it_stands_against_it() {
    let w = 0.038;
    let lines = inner_lines(w, 2.4 - w, 0.6, w, 0.0);
    assert!(lines.len() == 3 && lines.iter().zip([0.6, 1.2, 1.8]).all(|(a, b)| (a - b).abs() < 1e-12), "{lines:?}");
    // a stud at 2.4 would overlap the end stud of a 2.45 frame: it stands against it
    let lines = inner_lines(w, 2.45 - w, 0.6, w, 0.0);
    assert!(lines.len() == 4 && (lines[3] - (2.45 - 1.5 * w)).abs() < 1e-12, "{lines:?}");
    // 2.4 is on the end stud of a 2.42 frame: none
    assert_eq!(inner_lines(w, 2.42 - w, 0.6, w, 0.0).len(), 3);
    assert!(inner_lines(w, w + 0.01, 0.6, w, 0.0).is_empty());
}

/// The volume of a ring of members `w` wide and `depth` deep on the edges of a face `length`
/// by `height`, centred on them.
fn ring(length: f64, height: f64, w: f64, depth: f64) -> f64 {
    ((length + w) * (height + w) - (length - w) * (height - w)) * depth
}

#[test]
fn a_frame_is_closed_at_its_corners_butted_or_mitred() {
    // one bay and one row each: four members around one pane
    for (id, length, height, w, depth) in [("system.frame-timber-67x114", 0.9, 1.2, 0.067, 0.114), ("system.frame-aluminium-75", 1.0, 1.4, 0.05, 0.075)] {
        let s = typed(length, height, id);
        let parts = parts(&s).unwrap();
        let members: Vec<_> = parts.iter().filter(|p| p.class == "IfcMember").collect();
        assert_eq!(members.len(), 4, "{id}");
        let volume: f64 = members.iter().map(|p| p.solid.volume()).sum();
        assert!((volume - ring(length, height, w, depth)).abs() < 1e-9, "{id}: {volume} vs {}", ring(length, height, w, depth));
        // the left member reaches the outer corner, below the frame's line
        let left = members.iter().map(|p| p.solid.bounds()).find(|(_, hi)| hi.x < w && hi.z > height / 2.0).unwrap();
        assert!((left.0.z + w / 2.0).abs() < 1e-9, "{id}: {left:?}");
    }
    // the aluminium frame's left member is cut on the diagonal at both ends: as long as the
    // frame is high on its centre line, where the butted timber one reaches past both rails
    let left = |id: &str, length: f64, height: f64, w: f64| {
        let parts = parts(&typed(length, height, id)).unwrap();
        parts.iter().filter(|p| p.class == "IfcMember").find(|p| p.solid.bounds().1.x < w && p.solid.bounds().1.z > height / 2.0).unwrap().solid.volume()
    };
    assert!((left("system.frame-aluminium-75", 1.0, 1.4, 0.05) - 1.4 * 0.05 * 0.075).abs() < 1e-9);
    assert!((left("system.frame-timber-67x114", 0.9, 1.2, 0.067) - (1.2 + 0.067) * 0.067 * 0.114).abs() < 1e-9);
}

#[test]
fn a_curtain_wall_is_closed_where_its_members_meet() {
    // two bays and one row: the rows' lines stop against the mullions, which reach their faces
    let s = SystemDef { spacing: DVec2::new(1.5, 3.0), ..system(3.0, 3.0) };
    let parts = parts(&s).unwrap();
    let (w, depth) = (0.05, 0.15);
    let volume: f64 = parts.iter().filter(|p| p.class == "IfcMember").map(|p| p.solid.volume()).sum();
    let middle = (3.0 - w) * w * depth;
    assert!((volume - (ring(3.0, 3.0, w, depth) + middle)).abs() < 1e-9, "{volume}");
}

#[test]
fn a_curtain_wall_with_lines_of_its_own_has_its_members_there_and_bays_of_their_own() {
    use crate::element::{BayPanel, OwnGrid};
    // 6 by 3 in bays of 1.5: three lines along, one up, as lines of its own
    let plain = system(6.0, 3.0);
    let equal = OwnGrid::equal(6.0, 3.0, plain.spacing);
    assert_eq!((equal.along.clone(), equal.up.clone()), (vec![1.5, 3.0, 4.5], vec![1.5]));
    let same = SystemDef { grid: Some(equal.clone()), ..plain.clone() };
    let volume = |s: &SystemDef| parts(s).unwrap().iter().map(|p| p.solid.volume()).sum::<f64>();
    assert_eq!(parts(&same).unwrap().len(), parts(&plain).unwrap().len());
    assert!((volume(&same) - volume(&plain)).abs() < 1e-9);
    // a line moved, one taken away and one added: the members stand on them
    let own = OwnGrid { released: vec![], open_base: false, along: vec![1.0, 4.5], up: vec![1.0, 2.0], panels: vec![(0, 0, BayPanel::Open), (1, 1, BayPanel::Solid)] };
    let made = parts(&SystemDef { grid: Some(own.clone()), ..plain.clone() }).unwrap();
    let members: Vec<_> = made.iter().filter(|p| p.class == "IfcMember").collect();
    let panels: Vec<_> = made.iter().filter(|p| p.class == "IfcPlate" || p.class == "IfcCovering").collect();
    assert_eq!(made.iter().filter(|p| p.class == "IfcCovering").count(), 1, "the closed bay");
    // four vertical lines and three bays of four horizontal ones; nine bays less the open one
    assert_eq!((members.len(), panels.len()), (4 + 3 * 4, 9 - 1));
    let at = |x: f64| members.iter().any(|m| {
        let (lo, hi) = m.solid.bounds();
        (lo.x + hi.x) / 2.0 - x < 1e-9 && ((lo.x + hi.x) / 2.0 - x).abs() < 1e-9 && hi.z - lo.z > 2.9
    });
    assert!(at(1.0) && at(4.5) && !at(1.5) && !at(3.0));
    // lines out of order or closer than a member is wide are refused
    let bad = |along: Vec<f64>| parts(&SystemDef { grid: Some(OwnGrid { along, ..own.clone() }), ..plain.clone() });
    assert_eq!(bad(vec![4.5, 1.0]).err(), Some(Refusal::NotPositive));
    assert_eq!(bad(vec![1.0, 1.03]).err(), Some(Refusal::NotPositive));
    assert_eq!(bad(vec![1.0, 6.5]).err(), Some(Refusal::NotPositive));
    // and it is kept in the file
    let s = SystemDef { grid: Some(own), ..plain };
    assert_eq!(serde_json::from_str::<SystemDef>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
}

#[test]
fn a_system_too_big_to_generate_is_refused() {
    // a hundred metres of brickwork ten metres high: over 70 000 bricks
    assert_eq!(parts(&typed(100.0, 10.0, "system.masonry-waal-stretcher")).map(|p| p.len()), Err(Refusal::TooManyParts));
    let mut s = typed(3.0, 3.0, "system.timber-frame-140");
    s.system_type.as_mut().unwrap().layers[1].grid.bay = 0.0;
    assert_eq!(parts(&s).map(|p| p.len()), Err(Refusal::NotPositive), "a layer without bays");
}

#[test]
fn a_system_divides_its_bays_as_it_is_asked() {
    let library = Library::starter();
    let floor = SystemDef { base: 3.0, ..system(8.8, 6.0) }.laid(library.system_type("system.hollow-core-200").unwrap()).unwrap();
    // the widths of the slabs along the line, in millimetres
    let widths = |division: Option<Division>| -> Vec<i64> {
        let made = parts(&SystemDef { division, ..floor.clone() }).unwrap();
        let mut at: Vec<(f64, f64)> = of(&made, "hollow-core-concrete").iter().map(|p| (p.solid.bounds().0.x, p.solid.bounds().1.x)).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        at.iter().map(|(a, b)| ((b - a) * 1000.0).round() as i64).collect()
    };
    // slabs: whole ones from the start unless it is asked otherwise (3 apart at their feet)
    assert_eq!(widths(None), [1197, 1197, 1197, 1197, 1197, 1197, 1197, 399]);
    assert_eq!(widths(Some(Division::FromStart)), widths(None));
    assert_eq!(widths(Some(Division::FromEnd)), [399, 1197, 1197, 1197, 1197, 1197, 1197, 1197]);
    assert_eq!(widths(Some(Division::Centred)), [799, 1197, 1197, 1197, 1197, 1197, 1197, 799]);
    assert_eq!(widths(Some(Division::Equal)), [1254, 1254, 1254, 1254, 1254, 1254, 1254]);
    // a curtain wall: equal bays unless it is asked otherwise
    let wall = system(5.0, 3.0);
    let lines = |division: Option<Division>| faces(&SystemDef { division, ..wall.clone() })[0].lines(5.0).iter().map(|u| (u * 1000.0).round() as i64).collect::<Vec<_>>();
    assert_eq!(lines(None), [0, 1667, 3333, 5000]);
    assert_eq!(lines(Some(Division::FromStart)), [0, 1500, 3000, 4500, 5000]);
    assert_eq!(lines(Some(Division::FromEnd)), [0, 500, 2000, 3500, 5000]);
    assert_eq!(lines(Some(Division::Centred)), [0, 1000, 2500, 4000, 5000]);
    assert!(parts(&SystemDef { division: Some(Division::Centred), ..wall.clone() }).is_ok());
    // a row of slabs is no longer than the type's longest: 9 m for these
    let deep = SystemDef { height: 13.0, ..floor };
    assert!(of(&parts(&deep).unwrap(), "hollow-core-concrete").iter().all(|p| p.solid.bounds().1.y - p.solid.bounds().0.y < 6.5 + 1e-9));
}

#[test]
fn a_lying_system_is_laid_level_to_the_left_of_its_line_under_its_base() {
    let library = Library::starter();
    // 3.6 m of line, 6 m wide, its top at 3.0: three hollow-core slabs 1200 wide spanning 6 m
    let floor = SystemDef { base: 3.0, ..system(3.6, 6.0) }.laid(library.system_type("system.hollow-core-200").unwrap()).unwrap();
    let parts = parts(&floor).unwrap();
    let slabs = of(&parts, "hollow-core-concrete");
    assert_eq!(slabs.len(), 3, "{} parts", parts.len());
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for p in &parts {
        let (a, b) = p.solid.bounds();
        (lo, hi) = (lo.min(a), hi.max(b));
    }
    // slabs run to its edges: no joint round it
    assert!((lo - DVec3::new(0.0, 0.0, 2.8)).length() < 1e-6 && (hi - DVec3::new(3.6, 6.0, 3.0)).length() < 1e-6, "{lo} {hi}");
    let volume: f64 = parts.iter().map(|p| p.solid.volume()).sum();
    // three slabs with seven cores each, 110 wide and 138 high, from end to end
    let cores = 3.0 * 7.0 * (8.0 * 0.055 * 0.055 * (std::f64::consts::TAU / 16.0).sin() + 0.11 * 0.028) * 6.0;
    assert!((volume + cores - 3.6 * 6.0 * 0.2).abs() < 1e-6, "slabs and grout fill it but for the cores: {volume}");
    // a ceiling: tiles 600 square in a grid of profiles
    let ceiling = SystemDef { base: 2.6, ..system(3.0, 2.4) }.laid(library.system_type("system.ceiling-600x600").unwrap()).unwrap();
    let parts = super::parts(&ceiling).unwrap();
    assert_eq!(of(&parts, "mineral-fibre").len(), 20, "5 by 4 tiles");
    assert!(parts.iter().all(|p| p.solid.bounds().1.z <= 2.6 + 1e-9 && p.solid.bounds().0.z >= 2.6 - 0.038 - 1e-9));
    // a room that is no whole number of tiles: laid out from its middle, both ways, so the
    // cut tiles at either side are equal and more than half a tile (3.3 m: 450 either side
    // of four; 2.5 m: 350 either side of three)
    let ceiling = SystemDef { base: 2.6, ..system(3.3, 2.5) }.laid(library.system_type("system.ceiling-600x600").unwrap()).unwrap();
    let f = &faces(&ceiling)[0];
    let mm = |v: Vec<f64>| v.iter().map(|u| (u * 1000.0).round() as i64).collect::<Vec<_>>();
    assert_eq!(mm(f.lines(3.3)), [0, 450, 1050, 1650, 2250, 2850, 3300]);
    assert_eq!(mm(f.rows(2.5)), [0, 350, 950, 1550, 2150, 2500]);
    assert_eq!(of(&super::parts(&ceiling).unwrap(), "mineral-fibre").len(), 6 * 5);
    // tiles 600 by 1200
    let long = SystemDef { base: 2.6, ..system(3.0, 2.4) }.laid(library.system_type("system.ceiling-600x1200").unwrap()).unwrap();
    assert_eq!(of(&super::parts(&long).unwrap(), "mineral-fibre").len(), 5 * 2);
    // a gypsum board ceiling: channels at 500 with nothing between them, two layers of board under them
    let gypsum = SystemDef { base: 2.6, ..system(3.0, 2.4) }.laid(library.system_type("system.ceiling-gypsum-2").unwrap()).unwrap();
    let made = super::parts(&gypsum).unwrap();
    assert!(of(&made, "air").is_empty());
    let boards = of(&made, "gypsum-board");
    assert_eq!(boards.len(), 2 * 3, "three boards 1200 wide in either layer");
    assert!(boards.iter().all(|p| p.solid.bounds().1.z <= 2.6 - 0.027 + 1e-9 && p.solid.bounds().0.z >= 2.6 - 0.027 - 0.025 - 1e-9), "under the channels");
    assert!(of(&made, "steel").iter().all(|p| p.solid.bounds().0.z >= 2.6 - 0.027 - 1e-9 && p.solid.bounds().1.z <= 2.6 + 1e-9));
    // slats at 90
    let slats = SystemDef { base: 2.6, ..system(1.8, 1.2) }.laid(library.system_type("system.ceiling-timber-slats-90").unwrap()).unwrap();
    let made = super::parts(&slats).unwrap();
    assert!(made.iter().all(|p| p.material.as_deref() == Some("timber")));
    assert_eq!(made.iter().filter(|p| p.solid.bounds().1.y - p.solid.bounds().0.y > 1.0).count(), 21, "a slat on every line");
}

#[test]
fn a_lying_type_does_not_make_an_upright_system() {
    assert_eq!(system(3.0, 3.0).typed_from(&Library::starter(), "system.ceiling-600x600"), None);
    // nor an upright type a lying one
    let library = Library::starter();
    let floor = system(3.0, 3.0).laid(library.system_type("system.hollow-core-200").unwrap()).unwrap();
    assert!(floor.lies());
    assert_eq!(floor.clone().typed_from(&library, "system.timber-frame-140"), None);
    assert!(floor.typed_from(&library, "system.hollow-core-260").is_some_and(|s| s.lies()), "another lying type fits");
    assert_eq!(system(3.0, 3.0).laid(library.system_type("system.timber-frame-140").unwrap()), None);
    assert_eq!(system(3.0, 3.0).typed_from(&Library::starter(), "system.unknown"), None);
}

#[test]
fn a_typed_system_keeps_its_type_in_json_and_an_old_one_reads() {
    let s = opened(3.0, 3.0, "system.timber-frame-184", vec![Opening { along: 1.0, sill: 0.0, width: 0.9, height: 2.1, framing: None }]);
    let text = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<SystemDef>(&text).unwrap(), s);
    assert!(text.contains("\"openings\"") && !serde_json::to_string(&typed(3.0, 3.0, "system.timber-frame-184")).unwrap().contains("openings"));
    let old = r#"{"start":[0.0,0.0],"end":[3.0,0.0],"base":0.0,"height":3.0,"spacing":[1.5,1.5],"member":[0.05,0.15],"panel":0.02}"#;
    assert_eq!(serde_json::from_str::<SystemDef>(old).unwrap(), system(3.0, 3.0));
    assert!(!serde_json::to_string(&system(3.0, 3.0)).unwrap().contains("system_type"));
}

#[test]
fn a_system_of_any_type_and_size_is_made_of_whole_parts_or_refused() {
    let library = Library::starter();
    let mut c = crate::chance::Chance::new(21);
    let mut faults = Vec::new();
    for t in &library.system_types {
        let mut made = 0;
        for k in 0..14 {
            // from nothing and no number to some metres, the last two with an opening
            let sizes = [0.0, -1.0, f64::NAN, 0.01, 0.12, 0.4, 0.9, 1.7, 2.4, 3.1];
            let (length, height) = if k < 10 { (sizes[k], c.pick(&sizes[4..])) } else { (c.between(1.5, 3.2), c.between(2.2, 3.0)) };
            // (a floor or a ceiling is laid, the others stand)
            let mut s = if t.lying.is_some() { system(length, height).laid(t) } else { system(length, height).typed(t) }.unwrap();
            if k >= 12 {
                s.openings.push(Opening { along: c.between(-0.2, 1.0), sill: c.pick(&[0.0, 0.9]), width: c.pick(&[0.0, 0.9]), height: 1.1, framing: None });
            }
            let Ok(parts) = parts(&s) else { continue };
            made += 1;
            // (a length below nothing is the same line drawn the other way)
            if !(length.abs() > 0.0) {
                faults.push(format!("{}: made {length} long", t.id));
            }
            if let Some(part) = parts.iter().find(|p| p.solid.check().is_err() || !(p.solid.volume() > 0.0)) {
                faults.push(format!("{} of {length} by {height}, {:?}: {:?}", t.id, s.openings, part.solid.bounds()));
            }
        }
        if made == 0 {
            faults.push(format!("{} is never made", t.id));
        }
    }
    assert!(faults.is_empty(), "{}:\n{}", faults.len(), faults.join("\n"));
}

#[test]
fn a_curtain_wall_with_a_sloping_head_gets_a_member_along_it_and_its_glass_ends_there() {
    let p = DVec2::new;
    for id in [None, Some("system.curtain-wall-aluminium-1500"), Some("system.frame-aluminium-75")] {
        let whole = id.map_or(system(6.0, 3.0), |id| typed(6.0, 3.0, id));
        let mut s = whole.clone();
        s.outline = vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 1.8), p(0.0, 3.0)];
        let made = parts(&s).unwrap();
        // under the slope everywhere, by half a member at most outside the ends and the foot
        let head = |x: f64| 3.0 - x * 0.2;
        let half = s.member.x / 2.0;
        for q in made.iter().flat_map(|m| &m.solid.positions) {
            assert!(q.z <= head(q.x) + 1e-6 && q.z >= -half - 1e-6 && q.x >= -half - 1e-6 && q.x <= 6.0 + half + 1e-6, "{id:?}: {q}");
        }
        // one member runs along all of it
        let along = made.iter().filter(|m| m.class == "IfcMember").filter(|m| {
            let on: Vec<f64> = m.solid.positions.iter().filter(|q| (q.z - head(q.x)).abs() < 1e-6).map(|q| q.x).collect();
            on.iter().copied().fold(0.0, f64::max) - on.iter().copied().fold(6.0, f64::min) > 5.9
        });
        assert_eq!(along.count(), 1, "{id:?}");
        // the glass stops at the inside of that member
        let inside = s.member.x * (1.0_f64 + 0.04).sqrt();
        let glass: Vec<_> = made.iter().filter(|m| m.class == "IfcPlate").collect();
        assert!(!glass.is_empty() && glass.iter().flat_map(|m| &m.solid.positions).all(|q| q.z <= head(q.x) - inside + 1e-6), "{id:?}");
        // the ends keep their whole width
        assert!((made.iter().map(|m| m.solid.bounds().0.x).fold(9.0, f64::min) + half).abs() < 1e-6, "{id:?}");
        // the rectangle as an outline is the wall as it was
        s.outline = vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 3.0), p(0.0, 3.0)];
        assert_eq!(parts(&s).unwrap(), parts(&whole).unwrap());
    }
}

#[test]
fn a_grid_of_its_own_keeps_its_lines_where_they_stand_on_another_face() {
    use crate::{BayPanel, OwnGrid};
    let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
    let own = OwnGrid { open_base: true, along: vec![1.0, 2.0, 4.0], up: vec![1.0, 2.0], panels: vec![(0, 0, BayPanel::Door), (1, 1, BayPanel::Solid), (3, 2, BayPanel::Open)], released: vec![(0, None), (2, None), (4, None), (1, Some(1)), (3, Some(3))] };
    let size = DVec2::new(6.0, 3.0);
    assert_eq!(own.on_face(DVec2::ZERO, size, 0.05), own);
    // longer at both ends: nothing goes, the outer bays are wider
    let longer = own.on_face(DVec2::new(-1.0, 0.0), DVec2::new(9.0, 3.0), 0.05);
    assert!(near(&longer.along, &[2.0, 3.0, 5.0]) && longer.panels == own.panels && longer.released == own.released, "{longer:?}");
    // 1.5 m off its start and all above 2.5 m: the first line and bay go, the lines up stay
    let shorter = own.on_face(DVec2::new(1.5, 0.0), DVec2::new(4.5, 2.5), 0.05);
    assert!(near(&shorter.along, &[0.5, 2.5]) && near(&shorter.up, &[1.0, 2.0]), "{shorter:?}");
    assert_eq!((shorter.open_base, shorter.panels, shorter.released), (true, vec![(0, 1, BayPanel::Solid), (2, 2, BayPanel::Open)], vec![(1, None), (3, None), (0, Some(1)), (2, Some(3))]));
    // cut just past a line, at the end and from below: that line goes with the edge
    let cut = own.on_face(DVec2::new(0.0, 0.98), DVec2::new(4.02, 2.02), 0.05);
    assert!(near(&cut.along, &[1.0, 2.0]) && near(&cut.up, &[1.02]) && !cut.open_base, "{cut:?}");
    assert_eq!((cut.panels, cut.released), (vec![(1, 0, BayPanel::Solid)], vec![(0, None), (2, None)]));
}
