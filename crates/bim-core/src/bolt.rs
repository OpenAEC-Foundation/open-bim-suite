//! The body of a bolt: its head, washers, shank and nut as one closed solid, stacked along its
//! axis. The sizes come from the library's table (`bim_library::bolt`).

use crate::element::PartSolid;
use crate::solid::{Axes, Face, Solid};
use crate::Refusal;
use bim_library::bolt::{Bolt, Grade, Kind, Size};
use glam::{DVec2, DVec3};

/// The class of a bolt, a screw, a dowel or a nail.
pub const CLASS: &str = "IfcMechanicalFastener";
/// How thick the round face under a head and a nut is, by which they lie on their washer.
const FACE: f64 = 0.0006;

/// A stretch of a turned body: its outline, and from where to where along the axis.
type Stretch = (Vec<DVec2>, f64, f64);

/// The body made of `stretches` on each other along `axes.z`: of two that follow each other one
/// outline lies within the other.
fn stacked(axes: &Axes, stretches: &[Stretch]) -> Result<Solid, Refusal> {
    let mut positions = Vec::new();
    let mut faces = Vec::new();
    // of each stretch its lower and its upper ring, against the clock seen from the top
    let mut rings: Vec<[Vec<u32>; 2]> = Vec::new();
    // (a stretch without a length is left out)
    let stretches: Vec<&Stretch> = stretches.iter().filter(|s| s.2 - s.1 > 1e-9).collect();
    for (outline, from, to) in &stretches {
        let mut put = |z: f64| -> Vec<u32> {
            outline.iter().map(|p| { positions.push(axes.point(*p) + axes.z * z); positions.len() as u32 - 1 }).collect()
        };
        rings.push([put(*from), put(*to)]);
    }
    let back = |ring: &[u32]| ring.iter().rev().copied().collect::<Vec<u32>>();
    let area = |outline: &[DVec2]| (0..outline.len()).map(|k| outline[k].perp_dot(outline[(k + 1) % outline.len()])).sum::<f64>();
    for [low, high] in &rings {
        for k in 0..low.len() {
            let n = (k + 1) % low.len();
            faces.push(Face { rings: vec![vec![low[k], low[n], high[n], high[k]]] });
        }
    }
    if let (Some([first, _]), Some([_, last])) = (rings.first(), rings.last()) {
        faces.push(Face { rings: vec![back(first)] });
        faces.push(Face { rings: vec![last.clone()] });
    }
    for (k, pair) in rings.windows(2).enumerate() {
        let (under, over) = (&pair[0][1], &pair[1][0]);
        faces.push(Face { rings: if area(&stretches[k].0) > area(&stretches[k + 1].0) { vec![under.clone(), back(over)] } else { vec![back(over), under.clone()] } });
    }
    let solid = Solid { positions, faces };
    solid.check()?;
    Ok(solid)
}

/// How many sides a round of a bolt has: enough to look round, few enough for thousands of them.
const SIDES: usize = 16;

fn circle(d: f64) -> Vec<DVec2> {
    (0..SIDES).map(|k| DVec2::from_angle(std::f64::consts::TAU * k as f64 / SIDES as f64) * (d / 2.0)).collect()
}

/// A hexagon `flats` across its flats.
fn hexagon(flats: f64) -> Vec<DVec2> {
    let r = flats / 3f64.sqrt();
    (0..6).map(|k| DVec2::from_angle(std::f64::consts::FRAC_PI_3 * k as f64) * r).collect()
}

/// The end of a thread: turned down over its last pitch.
fn tip(size: &Size) -> f64 {
    size.d - 1.2 * size.pitch
}

/// `bolt` with what it holds between `from` and `to` along `dir` through `at`: its head on the
/// side of `to`, its nut on that of `from`. An anchor has its nut at `to` and ends `length` under
/// its own top; a bolt into a member ends in that.
pub fn body(bolt: &Bolt, at: DVec3, dir: DVec3, from: f64, to: f64) -> Result<Solid, Refusal> {
    let (Some(size), Some(form), Some((wide, thick))) = (Size::of(bolt.d), bolt.form(), bolt.washer()) else { return Err(Refusal::BoltsDoNotFit) };
    // stacked down from the head: `z` runs against `dir` from the face at `to`
    let axes = Axes::new(at + dir * to, dir.any_orthonormal_vector(), -dir)?;
    let grip = to - from;
    let shank = || circle(size.d);
    let (bearing, hex) = (circle(0.95 * form.flats), hexagon(form.flats));
    // corners that stand out past the washer need that round face between them
    let face = if form.flats / 3f64.sqrt() > 0.98 * wide / 2.0 { FACE } else { 0.0 };
    let mut all: Vec<Stretch> = Vec::new();
    let on = |yes: bool| if yes { thick } else { 0.0 };
    let head = on(bolt.washers.0);
    let washer = |all: &mut Vec<Stretch>, z: f64, yes: bool| if yes { all.push((circle(wide), z, z + thick)) };
    if bolt.kind == Kind::Anchor {
        // the thread's end stands a pitch past the nut
        let top = -head - form.nut - size.pitch;
        all.push((circle(tip(&size)), top, top + size.pitch));
        all.push((hex, -head - form.nut, -head - face));
        all.push((bearing, -head - face, -head));
        washer(&mut all, -head, bolt.washers.0);
        all.push((shank(), 0.0, top + bolt.length));
        return stacked(&axes, &all);
    }
    all.push((hex.clone(), -head - form.head, -head - face));
    all.push((bearing.clone(), -head - face, -head));
    washer(&mut all, -head, bolt.washers.0);
    let end = bolt.length - head;
    if bolt.kind == Kind::Into {
        all.push((shank(), 0.0, end));
        return stacked(&axes, &all);
    }
    if let Some(sleeve) = bolt.sleeve() {
        if grip <= 1e-6 || end - size.pitch < grip + sleeve.long + 1e-6 {
            return Err(Refusal::BoltsDoNotFit);
        }
        all.push((circle(sleeve.wide), 0.0, grip));
        all.push((circle(sleeve.open), grip, grip + sleeve.long));
        all.push((circle(sleeve.wide), grip + sleeve.long, end - size.pitch));
        all.push((circle(tip(&size)), end - size.pitch, end));
        return stacked(&axes, &all);
    }
    let foot = grip + on(bolt.washers.1);
    if grip <= 1e-6 || end < foot + form.nut + 0.5 * size.pitch {
        return Err(Refusal::BoltsDoNotFit);
    }
    all.push((shank(), 0.0, grip));
    washer(&mut all, grip, bolt.washers.1);
    all.push((bearing, foot, foot + face));
    all.push((hex, foot + face, foot + form.nut));
    let turned = (end - foot - form.nut).min(size.pitch);
    if end - turned > foot + form.nut + 1e-6 {
        all.push((shank(), foot + form.nut, end - turned));
    }
    all.push((circle(tip(&size)), end - turned, end));
    stacked(&axes, &all)
}

/// [`body`] as a part of a join.
pub fn part(bolt: &Bolt, at: DVec3, dir: DVec3, from: f64, to: f64) -> Result<PartSolid, Refusal> {
    Ok(PartSolid { class: CLASS, solid: body(bolt, at, dir, from, to)?, material: Some("steel".to_string()) })
}

/// Which of `bolts` each of the fasteners `bodies` of a connection is, both in the order they were
/// made; none for a plain rod, a dowel or a screw, of which no bolt is told.
pub fn matched(bodies: &[&Solid], bolts: &[Bolt]) -> Vec<Option<Bolt>> {
    if bodies.len() == bolts.len() {
        return bolts.iter().copied().map(Some).collect();
    }
    // a body weighs what its bolt does, to the thread that is drawn as a shank
    const NEAR: f64 = 0.08;
    let mut rest = bolts.iter().peekable();
    bodies.iter().map(|s| rest.next_if(|b| (s.volume() * 7850.0 / b.weight() - 1.0).abs() < NEAR).copied()).collect()
}

/// A bolt of diameter `d` that ends about `deep` in a solid member, under its head on a face `to`
/// off that member; none for no metric size.
pub fn ending(d: f64, deep: f64, to: f64, grade: Grade, washer: bool) -> Option<Bolt> {
    let mut bolt = Bolt { kind: Kind::Into, d, length: deep + to, grade, washers: (washer, false), wide: None };
    let thick = bolt.washer()?.1;
    // in whole 5 mm, and not past its hole
    bolt.length = ((deep + to + if washer { thick } else { 0.0 }) * 200.0 + 1e-6).floor() / 200.0;
    Some(bolt)
}

/// A threaded rod of diameter `d`, at least `deep` in the concrete, with its nut on a plate whose
/// top lies `to` over that; in whole 10 mm. None for no metric size.
pub fn anchor(d: f64, deep: f64, to: f64, grade: Grade, washer: bool) -> Option<Bolt> {
    let mut bolt = Bolt { kind: Kind::Anchor, d, length: 0.0, grade, washers: (washer, false), wide: None };
    let (nut, thick) = (bolt.form()?.nut, bolt.washer()?.1);
    let whole = deep + to + if washer { thick } else { 0.0 } + nut + Size::of(d)?.pitch;
    bolt.length = (whole * 100.0 - 1e-6).ceil() / 100.0;
    Some(bolt)
}

/// A screw or a nail with a flat round head on the face at `to`, its point `deep` past `at`.
pub fn screw(d: f64, at: DVec3, dir: DVec3, deep: f64, to: f64) -> Result<PartSolid, Refusal> {
    let axes = Axes::new(at + dir * to, dir.any_orthonormal_vector(), -dir)?;
    let solid = stacked(&axes, &[(circle(2.0 * d), -0.4 * d, 0.0), (circle(d), 0.0, (deep + to - d).max(0.5 * d)), (circle(0.4 * d), (deep + to - d).max(0.5 * d), (deep + to).max(d))])?;
    Ok(PartSolid { class: CLASS, solid, material: Some("steel".to_string()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bolt_has_its_head_on_one_side_and_its_nut_on_the_other_and_weighs_what_the_table_says() {
        for d in Size::all() {
            for grade in Grade::ALL {
                for washers in [(true, true), (false, true), (false, false)] {
                    let bolt = Bolt::for_grip(d, 0.04, grade, washers, None).unwrap();
                    let s = body(&bolt, DVec3::new(1.0, 2.0, 3.0), DVec3::X, -0.025, 0.015).unwrap_or_else(|why| panic!("M{} {}: {why:?}", d * 1000.0, grade.name()));
                    let (lo, hi) = s.bounds();
                    let (form, thick) = (bolt.form().unwrap(), bolt.washer().unwrap().1);
                    let head = if washers.0 { thick } else { 0.0 };
                    assert!((hi.x - (1.015 + head + form.head)).abs() < 1e-9 && (hi.x - lo.x - form.head - bolt.length).abs() < 1e-9, "{lo} {hi}");
                    // a thread past the nut, and not a hand of it
                    let past = 0.975 - if washers.1 { thick } else { 0.0 } - form.nut - lo.x;
                    assert!(past > 0.9 * Size::of(d).unwrap().pitch && past < 0.03, "M{}: {past}", d * 1000.0);
                    let kg = s.volume() * 7850.0;
                    assert!((kg / bolt.weight() - 1.0).abs() < 0.06, "M{} {}: {kg} and {}", d * 1000.0, grade.name(), bolt.weight());
                }
            }
        }
    }

    #[test]
    fn a_blind_bolt_opens_out_behind_the_wall_and_weighs_what_the_table_says() {
        for d in Size::all().filter(|d| Size::blind_hole(*d).is_some()) {
            let bolt = Bolt::blind(d, 0.025, Grade::C88).unwrap();
            // a plate of 15 on a wall of 10
            let s = body(&bolt, DVec3::ZERO, DVec3::X, -0.01, 0.015).unwrap_or_else(|why| panic!("M{}: {why:?}", d * 1000.0));
            let sleeve = bolt.sleeve().unwrap();
            let behind = s.positions.iter().filter(|p| p.x < -0.01 - 1e-9).map(|p| p.y.hypot(p.z)).fold(0.0, f64::max);
            let within = s.positions.iter().filter(|p| p.x > -0.01 + 1e-9 && p.x < 0.015 - 1e-9).map(|p| p.y.hypot(p.z)).fold(0.0, f64::max);
            assert!((behind - sleeve.open / 2.0).abs() < 1e-9 && within == 0.0, "M{}: {behind} {within}", d * 1000.0);
            assert!(sleeve.open > Size::blind_hole(d).unwrap() && sleeve.wide < Size::blind_hole(d).unwrap());
            let kg = s.volume() * 7850.0;
            assert!((kg / bolt.weight() - 1.0).abs() < 0.06, "M{}: {kg} and {}", d * 1000.0, bolt.weight());
        }
        assert_eq!((Bolt::blind(0.03, 0.025, Grade::C88), Size::blind_hole(0.016)), (None, Some(0.026)));
    }

    #[test]
    fn an_anchor_stands_past_its_nut_and_reaches_down_and_a_bolt_may_end_in_a_member() {
        let anchor = Bolt { kind: Kind::Anchor, d: 0.024, length: 0.5, grade: Grade::C46, washers: (true, false), wide: None };
        let (lo, hi) = body(&anchor, DVec3::ZERO, DVec3::Z, -0.4, 0.055).unwrap().bounds();
        // 55 of grout and plate, a washer of 4, a nut of 21.5 and a pitch of 3
        assert!((hi.z - 0.0835).abs() < 1e-9 && (lo.z - (0.0835 - 0.5)).abs() < 1e-9, "{lo} {hi}");
        let into = Bolt { kind: Kind::Into, d: 0.02, length: 0.12, grade: Grade::C88, washers: (true, false), wide: None };
        let (lo, hi) = body(&into, DVec3::ZERO, DVec3::Z, -0.1, 0.015).unwrap().bounds();
        assert!((hi.z - 0.0305).abs() < 1e-9 && (lo.z - (0.018 - 0.12)).abs() < 1e-9, "{lo} {hi}");
        // among screws and rods a bolt is told by what it weighs
        let rod = screw(0.02, DVec3::ZERO, DVec3::Y, 0.4, 0.002).unwrap().solid;
        let (one, two) = (body(&anchor, DVec3::ZERO, DVec3::Z, -0.4, 0.055).unwrap(), body(&into, DVec3::ZERO, DVec3::Z, -0.1, 0.015).unwrap());
        assert_eq!(matched(&[&rod, &one, &rod, &two], &[anchor, into]), [None, Some(anchor), None, Some(into)]);
        assert_eq!(matched(&[&one, &two], &[anchor, into]), [Some(anchor), Some(into)]);
        let nail = screw(0.004, DVec3::ZERO, DVec3::Y, 0.04, 0.002).unwrap().solid.bounds();
        assert!((nail.0.y + 0.04).abs() < 1e-9 && (nail.1.y - 0.0036).abs() < 1e-9);
    }
}
