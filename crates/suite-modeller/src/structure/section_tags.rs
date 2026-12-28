//! What a structural section says by itself: how thick the floors it cuts are, and the sizes of the
//! columns and beams it cuts or sees.

use crate::document::{Align, Note, SectionView, NOTE_HEIGHT};
use bim_core::element::PlanarForm;
use bim_core::{LinearKind, Model, Shape};
use glam::DVec2;
use std::f64::consts::FRAC_PI_2;

/// The kind of drawing (its key in the drawing standard) whose sections say this.
pub const KIND: &str = "structural-section";
/// The kind of a detail out of one: it says more of the same elements, with the mark and the
/// grade of a member and what floor it is.
pub const DETAIL: &str = "structural-detail";

/// Where the line v = 0 runs inside `ring` (points as u along the section and v away from it):
/// stretches of u, in order.
fn inside(ring: &[DVec2]) -> Vec<[f64; 2]> {
    let mut at: Vec<f64> = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .filter(|(a, b)| (a.y > 0.0) != (b.y > 0.0))
        .map(|(a, b)| a.x + (b.x - a.x) * a.y / (a.y - b.y))
        .collect();
    at.sort_by(f64::total_cmp);
    at.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
}

/// What section `s` of `model` says: each floor it cuts its thickness, over the middle of the
/// stretch cut; each column and beam its size, beside it. Of members behind one another only the
/// nearest is named. In a detail a member has its mark and its grade with it, and a floor what
/// system it is laid of (`named` gives the name of a system type). No line of the `levels` (their
/// heights) runs through what a floor says.
pub fn section_tags(model: &Model, s: &SectionView, levels: &[f64], visible: impl Fn(&bim_core::Element) -> bool, named: impl Fn(&str) -> Option<String>) -> Vec<Note> {
    let detail = s.drawing.as_deref() == Some(DETAIL);
    // a floor cut over less than this, and a beam seen shorter than this, says nothing (metres)
    let short = if detail { 0.25 } else { 1.0 };
    // members whose labels would stand nearer than this are one behind the other
    let same = if detail { 0.1 } else { 0.4 };
    let gap = s.scale * 0.001;
    let (along, away) = s.axes();
    let (from, along, away) = (DVec2::from(s.from), DVec2::from(along), DVec2::from(away));
    let length = DVec2::from(s.to).distance(from);
    let place = |p: DVec2| DVec2::new((p - from).dot(along), (p - from).dot(away));
    let (left, right) = s.crop.map_or((0.0, length), |(lo, hi)| (lo[0].max(0.0), hi[0].min(length)));
    let (foot, head) = s.crop.map_or((f64::NEG_INFINITY, f64::INFINITY), |(lo, hi)| (lo[1], hi[1]));
    let note = |at: DVec2, text: String, angle: f64| Note { at: at.to_array(), text, size: NOTE_HEIGHT, align: Align::Center, angle, level: false, face: Default::default(), ty: None, rule: None };
    // over a floor, or over the line of a level just above it
    let over = |top: f64| levels.iter().copied().filter(|l| *l > top && *l < top + gap + 1.2 * NOTE_HEIGHT * s.scale).fold(top, f64::max) + gap;
    let mut notes: Vec<Note> = Vec::new();
    // (how far away, where, what it says, how it is turned)
    let mut members: Vec<(f64, DVec2, String, f64)> = Vec::new();
    for e in model.iter().filter(|e| visible(e)) {
        match e.shape_in_project(&model.grid) {
            Shape::System(f) if f.lies() && f.system_type.as_ref().is_some_and(|t| !t.ceiling) => {
                let Some(thick) = f.lying_thickness() else { continue };
                let up = (f.end - f.start).normalize_or_zero().perp() * f.height;
                let ring = if f.outline.len() > 2 { f.outline.clone() } else { vec![f.start, f.end, f.end + up, f.start + up] };
                let system = f.system_type.as_ref().filter(|_| detail).and_then(|t| named(&t.id));
                floor(&mut notes, &note, &ring, f.base, system.unwrap_or_else(|| thickness(thick)), [left, right], [foot, head], &over, short, &place);
            }
            Shape::Planar(p) => {
                let thick = p.total_thickness();
                let PlanarForm::Slab { outline, top, role: bim_core::SlabRole::Floor, slope: None, .. } = &p.form else { continue };
                if e.zone.is_none() {
                    floor(&mut notes, &note, outline, *top, thickness(thick), [left, right], [foot, head], &over, short, &place);
                }
            }
            Shape::Linear(l) => {
                let Some(kind) = e.linear_kind().filter(|k| matches!(k, LinearKind::Column | LinearKind::Member) || super::named_along(e, &l)) else { continue };
                if e.is_pile() {
                    continue;
                }
                let Ok((lo, hi)) = l.profile.profile().map(|p| p.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q)))) else { continue };
                let half = (hi - lo) / 2.0;
                let (a, b) = (place(l.start.truncate()), place(l.end.truncate()));
                let size = l.profile.size_text();
                let name = if detail { [e.mark.as_deref(), Some(&*size), e.grade.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ") } else { size };
                if kind == LinearKind::Column {
                    // (halfway what is seen of it)
                    let at = (a + b) / 2.0;
                    let z = (l.start.z.min(l.end.z).max(foot) + l.start.z.max(l.end.z).min(head)) / 2.0;
                    // cut, or standing within the depth it looks
                    let high = (l.end.z - l.start.z).abs();
                    if at.y < -half.max_element() || at.y > s.depth || high < short {
                        continue;
                    }
                    // one lower than its text is long, as a pile cap, has it under it
                    if high < room(&name, s.scale).x {
                        members.push((at.y.max(0.0), DVec2::new(at.x, l.start.z.min(l.end.z) - gap - NOTE_HEIGHT * s.scale), name, 0.0));
                        continue;
                    }
                    members.push((at.y.max(0.0), DVec2::new(at.x - half.max_element() - gap, z), name, FRAC_PI_2));
                    continue;
                }
                let run = b - a;
                let rise = l.end.z - l.start.z;
                if !super::named_along(e, &l) {
                    // steeper than it lies: along it, in the middle of what is seen of it, where it
                    // stands in the section
                    let (low, high) = (l.start.z.min(l.end.z).max(foot), l.start.z.max(l.end.z).min(head));
                    if run.y.abs() > 0.2 * l.start.distance(l.end) || a.y.max(b.y) < -half.max_element() || a.y.min(b.y) > s.depth || high - low < short {
                        continue;
                    }
                    let turn = if run.x.abs() < 1e-6 { FRAC_PI_2 } else { (rise / run.x).atan() };
                    let z = (low + high) / 2.0;
                    let at = DVec2::new(a.x + run.x * (z - l.start.z) / rise, z);
                    members.push((((a.y + b.y) / 2.0).max(0.0), at - DVec2::from_angle(turn).perp() * (half.y + gap + NOTE_HEIGHT * s.scale), name, turn));
                    continue;
                }
                // the height its foot has `t` along it: that of a sloping one at that place, its
                // profile standing square to it (one that lies: under its lower end)
                let foot_at = |t: f64| match kind {
                    LinearKind::Member => l.start.z + rise * t + lo.y * l.start.distance(l.end) / run.length().max(1e-9),
                    _ => l.start.z.min(l.end.z) + lo.y,
                };
                let down = gap + NOTE_HEIGHT * s.scale;
                if (a.y > 0.0) != (b.y > 0.0) && run.y.abs() > run.x.abs() * 0.2 {
                    // it goes through the section
                    let t = a.y / (a.y - b.y);
                    members.push((0.0, DVec2::new(a.x + run.x * t, foot_at(t) - down), name, 0.0));
                } else if run.x.abs() > short && run.y.abs() < run.x.abs() * 0.2 && a.y.max(b.y) > -half.x && a.y.min(b.y) < s.depth {
                    // it runs along it: named in the middle of what is seen
                    let (u0, u1) = (a.x.min(b.x).max(left), a.x.max(b.x).min(right));
                    if u1 - u0 > short {
                        // (along a sloping one, read to the right)
                        let turn = if kind == LinearKind::Member { (rise / run.x).atan() } else { 0.0 };
                        let u = (u0 + u1) / 2.0;
                        members.push((((a.y + b.y) / 2.0).max(0.0), DVec2::new(u, foot_at((u - a.x) / run.x)) - DVec2::from_angle(turn).perp() * down, name, turn));
                    }
                }
            }
            _ => {}
        }
    }
    members.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut said: Vec<(DVec2, f64)> = Vec::new();
    for (_, at, text, angle) in members {
        if !(left..=right).contains(&at.x) || !(foot..=head).contains(&at.y) || said.iter().any(|(p, turn)| (*turn - angle).abs() < 0.01 && (at - *p).abs().max_element() < same) {
            continue;
        }
        said.push((at, angle));
        let new = note(at, text, angle);
        notes.extend(clear(new, &notes, s.scale));
    }
    notes
}

/// How long and how high `text` is on a drawing at 1 : `scale` (metres of the building).
fn room(text: &str, scale: f64) -> DVec2 {
    DVec2::new(text.chars().count() as f64 * 0.6, 1.2) * NOTE_HEIGHT * scale
}

/// The room `note` takes: its middle and half its size.
fn spot(note: &Note, scale: f64) -> (DVec2, DVec2) {
    let (r, at) = (room(&note.text, scale), DVec2::from(note.at));
    if note.angle > 1.0 {
        (at, DVec2::new(r.y, r.x) / 2.0)
    } else {
        // (one along a sloping beam takes the room of the box round it)
        let along = DVec2::from_angle(note.angle);
        (at + along.perp() * r.y / 2.0, (along.abs() * r.x + along.perp().abs() * r.y) / 2.0)
    }
}

/// Label `note` where it stands clear of `others`: moved on by lines of text, a lying one down and
/// an upright one along itself. None when one beside it says the same already, or when there is no
/// room near.
fn clear(mut note: Note, others: &[Note], scale: f64) -> Option<Note> {
    const TRIES: usize = 5;
    let step = NOTE_HEIGHT * scale * 1.3;
    for _ in 0..TRIES {
        let (at, half) = spot(&note, scale);
        let hit = others.iter().find(|o| {
            let (p, h) = spot(o, scale);
            let apart = (p - at).abs() - (h + half);
            apart.max_element() < 0.0
        });
        match hit {
            None => return Some(note),
            Some(o) if o.text == note.text && o.angle == note.angle => return None,
            Some(_) => note.at[1] -= step,
        }
    }
    None
}

/// How thick a floor is, as it is written in it.
fn thickness(thick: f64) -> String {
    format!("d={}", (thick * 1000.0).round() as i64)
}

/// Says over each stretch of a floor that is cut what it is.
#[allow(clippy::too_many_arguments)]
fn floor(notes: &mut Vec<Note>, note: &impl Fn(DVec2, String, f64) -> Note, ring: &[DVec2], top: f64, text: String, [left, right]: [f64; 2], [foot, head]: [f64; 2], over: &impl Fn(f64) -> f64, short: f64, place: &impl Fn(DVec2) -> DVec2) {
    let ring: Vec<DVec2> = ring.iter().map(|p| place(*p)).collect();
    for [a, b] in inside(&ring) {
        let (a, b) = (a.max(left), b.min(right));
        if b - a > short && (foot..=head).contains(&top) {
            notes.push(note(DVec2::new((a + b) / 2.0, over(top)), text.clone(), 0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Document, SectionKind};
    use bim_core::{Element, LinearDef, PlanarDef, ProfileDef, SlabRole, TileGrid};
    use glam::DVec3;

    #[test]
    fn labels_that_would_run_into_each_other_make_room() {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut beam = |x: f64, w: f64| {
            let shape = Shape::Linear(LinearDef { start: DVec3::new(x, -3.0, 2.8), end: DVec3::new(x, 3.0, 2.8), profile: ProfileDef::Rectangle { width: w, height: 0.5 }, roll: 0.0, role: Default::default() });
            model.add(Element::in_project(&grid, "Beam", Some("l".into()), shape)).unwrap();
        };
        // a row of the same beams, half a metre apart, and another between two of them further on
        for x in [2.0, 2.5, 3.0, 3.5, 8.0] {
            beam(x, 0.3);
        }
        beam(8.5, 0.2);
        let mut document = Document::default();
        let path = document.add_section_of(SectionKind::Section, "A", [0.0, 0.0], [12.0, 0.0], 5.0).unwrap();
        document.set_view_scale(&path, 100.0);
        let notes = section_tags(&model, document.section(&path).unwrap(), &[], |_| true, |_| None);
        let count = |t: &str| notes.iter().filter(|n| n.text == t).count();
        assert!(count("300×500") == 3 && count("200×500") == 1, "{notes:?}");
        for (i, a) in notes.iter().enumerate() {
            for b in &notes[i + 1..] {
                let ((p, h), (q, k)) = (spot(a, 100.0), spot(b, 100.0));
                assert!(((p - q).abs() - (h + k)).max_element() >= -1e-9, "{a:?} runs into {b:?}");
            }
        }
    }

    #[test]
    fn a_section_names_a_sloping_beam_under_it_and_along_it() {
        let grid = TileGrid::default();
        let mut document = Document::default();
        let path = document.add_section_of(SectionKind::Section, "A", [0.0, 0.0], [12.0, 0.0], 5.0).unwrap();
        document.set_view_scale(&path, 100.0);
        let said = |a: DVec3, b: DVec3| {
            let mut model = Model::new(grid);
            let shape = Shape::Linear(LinearDef { start: a, end: b, profile: ProfileDef::Rectangle { width: 0.2, height: 0.4 }, roll: 0.0, role: Default::default() });
            model.add(Element::in_project(&grid, "Rafter", Some("l".into()), shape)).unwrap();
            section_tags(&model, document.section(&path).unwrap(), &[], |_| true, |_| None)
        };
        // three up over four along: its foot is 200 x 5/4 under its axis, its text 350 square off that
        let (low, high) = (DVec3::new(2.0, 1.0, 3.0), DVec3::new(6.0, 1.0, 6.0));
        let down = 0.1 + NOTE_HEIGHT * 100.0;
        for (a, b) in [(low, high), (high, low)] {
            let notes = said(a, b);
            assert_eq!(notes.len(), 1);
            assert!((notes[0].angle - 0.75f64.atan()).abs() < 1e-9, "{notes:?}");
            assert!((notes[0].at[0] - (4.0 + 0.6 * down)).abs() < 1e-9 && (notes[0].at[1] - (4.5 - 0.25 - 0.8 * down)).abs() < 1e-9, "{notes:?}");
        }
        // four up over two along: along it too, beside its middle
        let (low, high) = (DVec3::new(4.0, 1.0, 2.0), DVec3::new(6.0, 1.0, 6.0));
        for (a, b) in [(low, high), (high, low)] {
            let notes = said(a, b);
            assert_eq!(notes.len(), 1, "{notes:?}");
            let (turn, off) = (2.0f64.atan(), 0.2 + down);
            assert!((notes[0].angle - turn).abs() < 1e-9 && (notes[0].at[0] - (5.0 + turn.sin() * off)).abs() < 1e-9 && (notes[0].at[1] - (4.0 - turn.cos() * off)).abs() < 1e-9, "{notes:?}");
        }
        // going through the section a quarter of the way up: under where it is cut
        let through = said(DVec3::new(5.0, -1.0, 3.0), DVec3::new(5.0, 3.0, 6.0));
        assert!(through.len() == 1 && through[0].angle == 0.0 && (through[0].at[1] - (3.75 - 0.25 - down)).abs() < 1e-9, "{through:?}");
    }

    #[test]
    fn a_structural_section_names_its_floors_columns_and_beams() {
        let grid = TileGrid::default();
        let mut model = Model::new(grid);
        let mut add = |name: &str, shape| model.add(Element::in_project(&grid, name, Some("l".into()), shape)).unwrap();
        let member = |a: DVec3, b: DVec3, profile| Shape::Linear(LinearDef { start: a, end: b, profile, roll: 0.0, role: Default::default() });
        let square = |w: f64, h: f64| ProfileDef::Rectangle { width: w, height: h };
        // two columns behind one another, a third too far away
        for y in [1.0, 1.8, 30.0] {
            add("Column", member(DVec3::new(2.0, y, 0.0), DVec3::new(2.0, y, 3.0), square(0.4, 0.4)));
        }
        // a beam through the section and one along it
        add("Beam", member(DVec3::new(5.0, -3.0, 2.8), DVec3::new(5.0, 3.0, 2.8), square(0.3, 0.5)));
        add("Beam", member(DVec3::new(6.0, 1.0, 2.8), DVec3::new(10.0, 1.0, 2.8), square(0.2, 0.6)));
        let outline = [(0.0, -4.0), (8.0, -4.0), (8.0, 4.0), (0.0, 4.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
        add("Floor", Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes: Vec::new(), top: 3.2, bulges: Vec::new(), role: SlabRole::Floor, slope: None }, thickness: 0.25, openings: Vec::new(), build_up: None }));
        let mut document = Document::default();
        let path = document.add_section_of(SectionKind::Section, "A", [0.0, 0.0], [12.0, 0.0], 5.0).unwrap();
        document.set_view_scale(&path, 100.0);
        let notes = section_tags(&model, document.section(&path).unwrap(), &[], |_| true, |_| None);
        let mut said: Vec<(&str, [i64; 2])> = notes.iter().map(|n| (n.text.as_str(), n.at.map(|v| (v * 1000.0).round() as i64))).collect();
        said.sort();
        // 1 mm on paper off what they name; under a beam its text hangs from its foot
        assert_eq!(said, [("200×600", [8000, 2150]), ("300×500", [5000, 2200]), ("400×400", [1700, 1500]), ("d=250", [4000, 3300])], "{notes:?}");
        assert_eq!(notes.iter().filter(|n| n.angle > 1.0).count(), 1, "the column's reads upwards");
        // a level 60 over the floor: what the floor says stands over its line
        let notes = section_tags(&model, document.section(&path).unwrap(), &[0.0, 3.26, 6.0], |_| true, |_| None);
        assert!(notes.iter().any(|n| n.text == "d=250" && (n.at[1] - 3.36).abs() < 1e-9), "{notes:?}");
        // cropped to its right half
        document.set_crop(&path, Some(([4.5, 0.0], [12.0, 4.0])));
        let notes = section_tags(&model, document.section(&path).unwrap(), &[], |_| true, |_| None);
        assert!(notes.iter().all(|n| n.at[0] > 4.5) && notes.len() == 3, "{notes:?}");
        // a detail of the beam it goes through says more of it, and names the short stretch of floor
        let mut beam = model.iter().find(|e| e.name == "Beam").unwrap().clone();
        (beam.mark, beam.grade) = (Some("B12".into()), Some("C45/55".into()));
        model.edit_connected(vec![beam], &[]).unwrap();
        document.set_crop(&path, Some(([4.6, 1.9], [5.4, 3.6])));
        document.set_view_drawing(&path, Some(DETAIL.into()));
        document.set_view_scale(&path, 10.0);
        let notes = section_tags(&model, document.section(&path).unwrap(), &[], |_| true, |_| None);
        let mut said: Vec<&str> = notes.iter().map(|n| n.text.as_str()).collect();
        said.sort();
        assert_eq!(said, ["B12 300×500 C45/55", "d=250"], "{notes:?}");
    }
}
