//! What a structural section says by itself: how thick the floors it cuts are, and the sizes of the
//! columns and beams it cuts or sees.

use crate::document::{Align, Note, SectionView, NOTE_HEIGHT};
use bim_core::element::PlanarForm;
use bim_core::{LinearKind, Model, Shape};
use glam::DVec2;

/// The kind of drawing (its key in the drawing standard) whose sections say this.
pub const KIND: &str = "structural-section";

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
/// nearest is named.
pub fn section_tags(model: &Model, s: &SectionView, visible: impl Fn(&bim_core::Element) -> bool) -> Vec<Note> {
    // a floor cut over less than this, and a beam seen shorter than this, says nothing (metres)
    const SHORT: f64 = 1.0;
    // members whose labels would stand nearer than this are one behind the other
    const SAME: f64 = 0.4;
    let gap = s.scale * 0.001;
    let (along, away) = s.axes();
    let (from, along, away) = (DVec2::from(s.from), DVec2::from(along), DVec2::from(away));
    let length = DVec2::from(s.to).distance(from);
    let place = |p: DVec2| DVec2::new((p - from).dot(along), (p - from).dot(away));
    let (left, right) = s.crop.map_or((0.0, length), |(lo, hi)| (lo[0].max(0.0), hi[0].min(length)));
    let (foot, head) = s.crop.map_or((f64::NEG_INFINITY, f64::INFINITY), |(lo, hi)| (lo[1], hi[1]));
    let note = |at: DVec2, text: String, angle: f64| Note { at: at.to_array(), text, size: NOTE_HEIGHT, align: Align::Center, angle, level: false, face: Default::default(), ty: None };
    let mut notes = Vec::new();
    // (how far away, where, what it says, upright)
    let mut members: Vec<(f64, DVec2, String, bool)> = Vec::new();
    for e in model.iter().filter(|e| visible(e)) {
        match e.shape_in_project(&model.grid) {
            Shape::System(f) if f.lies() && f.system_type.as_ref().is_some_and(|t| !t.ceiling) => {
                let Some(thick) = f.lying_thickness() else { continue };
                let up = (f.end - f.start).normalize_or_zero().perp() * f.height;
                let ring = if f.outline.len() > 2 { f.outline.clone() } else { vec![f.start, f.end, f.end + up, f.start + up] };
                floor(&mut notes, &note, &ring, f.base, thick, [left, right], [foot, head], gap, SHORT, &place);
            }
            Shape::Planar(p) => {
                let thick = p.total_thickness();
                let PlanarForm::Slab { outline, top, role: bim_core::SlabRole::Floor, slope: None, .. } = &p.form else { continue };
                if e.zone.is_none() {
                    floor(&mut notes, &note, outline, *top, thick, [left, right], [foot, head], gap, SHORT, &place);
                }
            }
            Shape::Linear(l) => {
                let Some(kind) = e.linear_kind().filter(|k| matches!(k, LinearKind::Column | LinearKind::Beam)) else { continue };
                if e.is_pile() {
                    continue;
                }
                let Ok((lo, hi)) = l.profile.profile().map(|p| p.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q)))) else { continue };
                let half = (hi - lo) / 2.0;
                let (a, b) = (place(l.start.truncate()), place(l.end.truncate()));
                let name = l.profile.size_text();
                if kind == LinearKind::Column {
                    let (at, z) = ((a + b) / 2.0, (l.start.z + l.end.z) / 2.0);
                    // cut, or standing within the depth it looks
                    if at.y < -half.max_element() || at.y > s.depth || (l.end.z - l.start.z).abs() < SHORT {
                        continue;
                    }
                    members.push((at.y.max(0.0), DVec2::new(at.x - half.max_element() - gap, z), name, true));
                    continue;
                }
                let run = b - a;
                let under = l.start.z.min(l.end.z) + lo.y - gap - NOTE_HEIGHT * s.scale;
                if (a.y > 0.0) != (b.y > 0.0) && run.y.abs() > run.x.abs() * 0.2 {
                    // it goes through the section
                    members.push((0.0, DVec2::new(a.x + run.x * a.y / (a.y - b.y), under), name, false));
                } else if run.x.abs() > SHORT && run.y.abs() < run.x.abs() * 0.2 && a.y.max(b.y) > -half.x && a.y.min(b.y) < s.depth {
                    // it runs along it: named in the middle of what is seen
                    let (u0, u1) = (a.x.min(b.x).max(left), a.x.max(b.x).min(right));
                    if u1 - u0 > SHORT {
                        members.push((((a.y + b.y) / 2.0).max(0.0), DVec2::new((u0 + u1) / 2.0, under), name, false));
                    }
                }
            }
            _ => {}
        }
    }
    members.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut named: Vec<(DVec2, bool)> = Vec::new();
    for (_, at, text, upright) in members {
        if !(left..=right).contains(&at.x) || !(foot..=head).contains(&at.y) || named.iter().any(|(p, u)| *u == upright && (at - *p).abs().max_element() < SAME) {
            continue;
        }
        named.push((at, upright));
        notes.push(note(at, text, if upright { std::f64::consts::FRAC_PI_2 } else { 0.0 }));
    }
    notes
}

/// Says over each stretch of a floor that is cut how thick it is.
#[allow(clippy::too_many_arguments)]
fn floor(notes: &mut Vec<Note>, note: &impl Fn(DVec2, String, f64) -> Note, ring: &[DVec2], top: f64, thick: f64, [left, right]: [f64; 2], [foot, head]: [f64; 2], gap: f64, short: f64, place: &impl Fn(DVec2) -> DVec2) {
    let ring: Vec<DVec2> = ring.iter().map(|p| place(*p)).collect();
    for [a, b] in inside(&ring) {
        let (a, b) = (a.max(left), b.min(right));
        if b - a > short && (foot..=head).contains(&top) {
            notes.push(note(DVec2::new((a + b) / 2.0, top + gap), format!("d={}", (thick * 1000.0).round() as i64), 0.0));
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
        let notes = section_tags(&model, document.section(&path).unwrap(), |_| true);
        let mut said: Vec<(&str, [i64; 2])> = notes.iter().map(|n| (n.text.as_str(), n.at.map(|v| (v * 1000.0).round() as i64))).collect();
        said.sort();
        // 1 mm on paper off what they name; under a beam its text hangs from its foot
        assert_eq!(said, [("200×600", [8000, 2150]), ("300×500", [5000, 2200]), ("400×400", [1700, 1500]), ("d=250", [4000, 3300])], "{notes:?}");
        assert_eq!(notes.iter().filter(|n| n.angle > 1.0).count(), 1, "the column's reads upwards");
        // cropped to its right half
        document.set_crop(&path, Some(([4.5, 0.0], [12.0, 4.0])));
        let notes = section_tags(&model, document.section(&path).unwrap(), |_| true);
        assert!(notes.iter().all(|n| n.at[0] > 4.5) && notes.len() == 3, "{notes:?}");
    }
}
