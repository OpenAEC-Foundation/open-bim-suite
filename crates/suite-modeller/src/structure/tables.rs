//! The tables on the sheet of an assembly, made again from the model with every change of it: the
//! bending schedule of the bars in its elements and the list of what is cast in them; and that of
//! the precast planks of a level on its laying plan. Each is a view of its own that shows nothing
//! of the model (`schedule` in its presentation says which table, of which group, element or
//! level), so it stands on a sheet and moves there as any view.

use crate::document::{Align, Note, PlanView, NOTE_HEIGHT};
use bim_core::{Element, ElementId, Model, Shape};
use bim_library::bolt::{Bolt, Kind};
use openaec_ui::Language;
use std::collections::BTreeMap;

/// The height of a row, and the room before and after a text (millimetres on paper).
const ROW: f64 = 5.0;
/// Between a table and where it goes on beside itself.
const BESIDE: f64 = 5.0;
const PAD: f64 = 1.5;
/// The height of the title (metres on paper).
const TITLE: f64 = 0.0035;

/// The rows of the bending schedule: per row its element, its cells and its weight (kg). They are
/// marked 1, 2, 3 … through the project.
pub fn bar_rows(model: &Model, words: &[&'static str; 22]) -> Vec<(ElementId, [String; 10], f64)> {
    bar_rows_of(model.iter().filter_map(|e| Some((e, crate::element_props::bars_of(model, e)?.ok()?))), words)
}

/// As `bar_rows`, of elements whose bars are counted already.
pub fn bar_rows_of<'a, R: AsRef<[bim_core::reinforcement::BarRow]>>(of: impl Iterator<Item = (&'a Element, R)>, words: &[&'static str; 22]) -> Vec<(ElementId, [String; 10], f64)> {
    use bim_core::reinforcement::{BarKind, BarShape};
    let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
    let mut rows = Vec::new();
    for (e, bars) in of {
        for bar in bars.as_ref() {
            // (an extra by what it is for: additional bars, a starter net)
            let sort = bar.extra.and_then(|k| e.extras.get(k)).map(|x| crate::element_props::sort_name(x.sort(), crate::app::widgets::standalone_language()));
            let kind = match bar.kind {
                BarKind::Top => words[11],
                BarKind::Bottom => words[12],
                BarKind::Stirrup => words[13],
                BarKind::NetBottom => words[14],
                BarKind::NetTop => words[15],
                BarKind::Extra => words[17],
                BarKind::Lying => words[20],
                BarKind::Side if matches!(bar.shape, BarShape::Hairpin(..)) => crate::app::widgets::standalone_language().text("Onderstaaf dwars", "Bottom bar across"),
                BarKind::Side => crate::app::widgets::standalone_language().text("Flankstaaf", "Side bar"),
                BarKind::Standing => words[21],
            };
            let (form, legs) = match bar.shape {
                BarShape::Straight => (words[16], None),
                BarShape::Stirrup(a, b) => (words[13], Some((a, b))),
                BarShape::Hoop(d) => (words[13], Some((d, d))),
                BarShape::Hairpin(a, b) => (words[18], Some((a, b))),
                BarShape::Starter(a, b) => (words[19], Some((a, b))),
            };
            let cells = [
                e.name.clone(),
                (rows.len() + 1).to_string(),
                sort.unwrap_or(kind).to_string(),
                mm(bar.diameter),
                bar.count.to_string(),
                form.to_string(),
                legs.map_or(String::new(), |(a, _)| mm(a)),
                legs.map_or(String::new(), |(_, b)| mm(b)),
                mm(bar.length),
                format!("{:.1}", bar.weight()),
            ];
            rows.push((e.id, cells, bar.weight()));
        }
    }
    rows
}

/// What the columns of the bolt schedule are called.
pub fn bolt_columns(l: Language) -> [&'static str; 9] {
    [
        l.text("Aantal", "Number"),
        l.text("Bout", "Bolt"),
        l.text("Klasse", "Class"),
        l.text("Norm", "Standard"),
        l.text("Moeren", "Nuts"),
        l.text("Ringen", "Washers"),
        l.text("Verbindingen", "Connections"),
        l.text("Per stuk (kg)", "Each (kg)"),
        l.text("Gewicht (kg)", "Weight (kg)"),
    ]
}

/// The rows of the bolt schedule: the equal bolts of the connections (their ids and bolts)
/// together, the smallest first, each with the connections it is in; and their total.
pub fn bolt_rows<'a>(connections: impl Iterator<Item = (u64, &'a [Bolt])>, l: Language) -> Vec<([String; 9], Vec<u64>)> {
    let um = |v: f64| (v * 1e6).round() as i64;
    let mut kinds: BTreeMap<_, (Bolt, usize, Vec<u64>)> = BTreeMap::new();
    for (id, bolts) in connections {
        for b in bolts {
            let (_, count, of) = kinds.entry((b.kind, um(b.d), um(b.length), b.grade, b.washers, b.wide.map(|w| um(w.0)))).or_insert((*b, 0, Vec::new()));
            *count += 1;
            if of.last() != Some(&id) {
                of.push(id);
            }
        }
    }
    let with = |count: usize, standard: &str| if count == 0 { String::new() } else { format!("{count} × {standard}") };
    let mut all = 0.0;
    let mut rows: Vec<([String; 9], Vec<u64>)> = kinds
        .into_values()
        .map(|(b, count, of)| {
            all += b.weight() * count as f64;
            let what = match b.kind {
                Kind::Anchor => l.text("ankerstaaf", "anchor rod"),
                Kind::Into | Kind::Through => b.standard(),
            };
            let cells = [
                count.to_string(),
                b.name(),
                b.grade.name().to_string(),
                what.to_string(),
                with(count * b.nuts(), b.nut_standard()),
                with(count * b.washer_count(), b.washer_standard()),
                of.len().to_string(),
                format!("{:.2}", b.weight()),
                format!("{:.1}", b.weight() * count as f64),
            ];
            (cells, of)
        })
        .collect();
    if rows.len() > 1 {
        let mut last: [String; 9] = Default::default();
        (last[0], last[1], last[8]) = (rows.iter().filter_map(|r| r.0[0].parse::<usize>().ok()).sum::<usize>().to_string(), l.text("totaal", "total").to_string(), format!("{all:.1}"));
        rows.push((last, Vec::new()));
    }
    rows
}

/// What is cast in the elements `members`: per kind and size how many, and in what.
fn cast_in_rows(model: &Model, members: &[ElementId], l: Language) -> Vec<Vec<String>> {
    let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
    let mut kinds: BTreeMap<(String, String, String), (usize, Vec<String>)> = BTreeMap::new();
    for e in members.iter().filter_map(|id| model.get(*id)) {
        let (Some(c), Shape::Point(p)) = (&e.cast_in, &e.shape) else { continue };
        let said = if c.designation.is_empty() { c.kind.designation(p.size) } else { c.designation.clone() };
        let (count, hosts) = kinds.entry((c.kind.name(l == Language::Dutch).to_string(), said, mm(p.size.z))).or_default();
        *count += 1;
        let host = model.get(c.host).map_or(String::new(), |h: &Element| h.name.clone());
        if !host.is_empty() && !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    kinds.into_iter().map(|((kind, said, long), (count, mut hosts))| {
        hosts.sort();
        vec![kind, said, long, count.to_string(), hosts.join(", ")]
    }).collect()
}

/// The rows of the table of the precast `planks` of a level: a row per mark, called `name` by what
/// it is, with how many there are of it and their area together (m²).
pub(super) fn plank_rows(planks: &[super::Plank], words: &[&'static str; 8], l: Language, name: impl Fn(ElementId) -> String) -> Vec<Vec<String>> {
    let mut marks: BTreeMap<usize, (&super::Plank, usize)> = BTreeMap::new();
    for p in planks {
        marks.entry(p.mark).or_insert((p, 0)).1 += 1;
    }
    let area = |p: &super::Plank, count: usize| p.sizes[0] as f64 * p.sizes[1] as f64 / 1e6 * count as f64;
    let mut rows = vec![vec![words[2], words[3], words[4], words[5], words[6], words[7], "m²"].into_iter().map(str::to_string).collect::<Vec<_>>()];
    rows.extend(marks.iter().map(|(mark, (p, count))| {
        vec![format!("P{mark}"), name(p.floor), p.sizes[0].to_string(), p.sizes[1].to_string(), p.sizes[2].to_string(), count.to_string(), format!("{:.1}", area(p, *count))]
    }));
    if !planks.is_empty() {
        let mut last = vec![String::new(); 7];
        (last[1], last[5], last[6]) = (l.text("totaal", "total").to_string(), planks.len().to_string(), format!("{:.1}", planks.iter().map(|p| area(p, 1)).sum::<f64>()));
        rows.push(last);
    }
    rows
}

/// The rows of the general notes: how sizes and heights are given (`zero` is where the project's
/// zero lies on NAP), what strength each kind of member of the model has and how much concrete
/// covers its bars; then the lines typed there.
fn general_rows(model: &Model, zero: Option<f64>, own: &[String], l: Language) -> Vec<Vec<String>> {
    use bim_core::element::PlanarForm;
    use bim_core::LinearKind;
    let mut rows = vec![
        vec![l.text("Maten", "Sizes").to_string(), l.text("in millimetres", "in millimetres").to_string()],
        vec![l.text("Hoogten", "Heights").to_string(), l.text("ten opzichte van peil", "from the project's zero").to_string()],
    ];
    if zero.is_some() {
        rows.push(vec![l.text("Peil", "Zero").to_string(), bim_core::nap::level_label(0.0, zero, bim_core::LevelBasis::Nap)]);
    }
    // the kinds in the order they are built
    let kinds = [l.text("Palen", "Piles"), l.text("Wanden", "Walls"), l.text("Kolommen", "Columns"), l.text("Balken", "Beams"), l.text("Vloeren", "Floors")];
    let kind = |e: &Element| match &e.shape {
        Shape::Linear(_) if e.is_pile() => Some(0),
        Shape::Linear(_) => match e.linear_kind()? {
            LinearKind::Column => Some(2),
            LinearKind::Beam => Some(3),
            _ => None,
        },
        Shape::Planar(p) => match p.form {
            PlanarForm::Wall { .. } => Some(1),
            PlanarForm::Slab { .. } => Some(4),
            _ => None,
        },
        _ => None,
    };
    let (mut grades, mut covers) = (vec![std::collections::BTreeSet::new(); kinds.len()], vec![std::collections::BTreeSet::new(); kinds.len()]);
    for e in model.iter() {
        let Some(k) = kind(e) else { continue };
        grades[k].extend(e.grade.clone());
        covers[k].extend(e.reinforcement.as_ref().map(|r| r.cover).or(e.nets.as_ref().map(|n| n.cover)).map(|c| (c * 1000.0).round() as i64));
    }
    for (k, name) in kinds.into_iter().enumerate() {
        if grades[k].is_empty() {
            continue;
        }
        let mut said = grades[k].iter().cloned().collect::<Vec<_>>().join(", ");
        if !covers[k].is_empty() {
            said += &format!(" · {} {}", l.text("dekking", "cover"), covers[k].iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
        }
        rows.push(vec![name.to_string(), said]);
    }
    rows.extend(own.iter().enumerate().map(|(k, line)| vec![(k + 1).to_string(), line.clone()]));
    rows
}

/// The table view `plan` is, when it is one: its texts and its lines; `planks` gives the title and
/// the rows of the precast planks of a level. A table higher than its view says it may be
/// (`table_high`, millimetres on paper) goes on beside itself, under the same heads. Its crop is
/// made as large as the table, from the upper left corner at the origin.
pub fn assembly_table(model: &Model, plan: &mut PlanView, words: &[&'static str; 22], planks: impl Fn(&str) -> (&'static str, Vec<Vec<String>>), zero: Option<f64>) -> Option<(Vec<Note>, Vec<[[f64; 2]; 2]>)> {
    let of = &plan.presentation["schedule"];
    let (what, group, level) = (of["of"].as_str()?.to_string(), of["group"].as_u64(), of["level"].as_str().map(str::to_string));
    let element = of["element"].as_u64().map(ElementId);
    if group.is_none() && level.is_none() && element.is_none() {
        return None;
    }
    let l = crate::app::widgets::standalone_language();
    let members = group.and_then(|g| model.group(g)).map(|g| g.members.clone()).unwrap_or_default();
    let (title, mut rows, numbers): (&str, Vec<Vec<String>>, &[usize]) = if let ("planks", Some(level)) = (what.as_str(), &level) {
        let (title, rows) = planks(level);
        (title, rows, &[2, 3, 4, 5, 6])
    } else if what == "notes" {
        let own: Vec<String> = of["lines"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).map(str::to_string).collect();
        (l.text("Algemene opmerkingen", "General notes"), general_rows(model, zero, &own, l), &[])
    } else if what == "bars" {
        // by its mark first: that is what the labels in the plan say
        let own: Vec<_> = match element {
            // the sheet of one piece: its own bars, counted from 1
            Some(id) => bar_rows_of(model.get(id).and_then(|e| Some((e, crate::element_props::bars_of(model, e)?.ok()?))).into_iter(), words),
            None => bar_rows(model, words).into_iter().filter(|(id, ..)| members.contains(id)).collect(),
        };
        let total: f64 = own.iter().map(|r| r.2).sum();
        let mut rows = vec![vec![words[2], words[1], words[3], words[4], words[5], words[6], words[7], words[8], words[9], words[10]].into_iter().map(str::to_string).collect::<Vec<_>>()];
        rows.extend(own.into_iter().map(|(_, mut cells, _)| {
            cells.swap(0, 1);
            cells.to_vec()
        }));
        let mut last = vec![String::new(); 10];
        (last[1], last[9]) = (l.text("totaal", "total").to_string(), format!("{total:.1}"));
        rows.push(last);
        (words[0], rows, &[3, 4, 6, 7, 8, 9])
    } else {
        let mut rows = vec![[l.text("Soort", "Kind"), l.text("Aanduiding", "Designation"), l.text("Lengte (mm)", "Length (mm)"), l.text("Aantal", "Number"), l.text("In", "In")].map(str::to_string).to_vec()];
        rows.extend(cast_in_rows(model, &members, l));
        (l.text("Instortvoorzieningen", "Cast-in items"), rows, &[2, 3])
    };
    if rows.len() == 1 {
        rows.push(vec![l.text("geen", "none").to_string()]);
    }
    let face = crate::typeface::Face::default();
    let wide = |text: &str| f64::from(face.measure(text, (NOTE_HEIGHT * 10_000.0) as f32)) / 10.0;
    let columns = rows[0].len();
    let widths: Vec<f64> = (0..columns).map(|c| rows.iter().filter_map(|r| r.get(c)).map(|t| wide(t)).fold(0.0, f64::max) + 2.0 * PAD).collect();
    let edge: Vec<f64> = std::iter::once(0.0).chain(widths.iter().scan(0.0, |x, w| { *x += w; Some(*x) })).collect();
    let full = edge[columns];
    // millimetres on paper, down from the top, in metres of the drawing
    let unit = plan.scale / 1000.0;
    let at = |x: f64, y: f64| [x * unit, -y * unit];
    let note = |x: f64, y: f64, text: &str, size: f64, align: Align| Note { at: at(x, y), text: text.to_string(), size, align, angle: 0.0, level: false, ty: None, face: face.clone() };
    let mut notes = vec![note(0.0, 5.0, title, TITLE, Align::Left)];
    let mut lines: Vec<[[f64; 2]; 2]> = Vec::new();
    let top = 8.0;
    // the heads and at least one row under them
    let high = plan.presentation["table_high"].as_str().and_then(|t| t.trim().replace(',', ".").parse::<f64>().ok()).filter(|h| *h > 0.0);
    let most = high.map_or(usize::MAX, |high| (((high - top) / ROW).floor() as usize).max(2) - 1);
    let parts: Vec<&[Vec<String>]> = rows[1..].chunks(most.min(rows.len())).collect();
    let (mut left, mut bottom) = (0.0, top);
    for part in &parts {
        for (r, row) in std::iter::once(&rows[0]).chain(part.iter()).enumerate() {
            let foot = top + (r + 1) as f64 * ROW - 1.4;
            for (c, text) in row.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
                // (figures stand under each other by their last)
                let (x, align) = if numbers.contains(&c) { (edge[c + 1] - PAD, Align::Right) } else { (edge[c] + PAD, Align::Left) };
                notes.push(note(left + x, foot, text, NOTE_HEIGHT, align));
            }
        }
        let foot = top + (part.len() + 1) as f64 * ROW;
        lines.extend(edge.iter().map(|x| [at(left + x, top), at(left + x, foot)]));
        lines.extend((0..=part.len() + 1).map(|r| top + r as f64 * ROW).map(|y| [at(left, y), at(left + full, y)]));
        bottom = f64::max(bottom, foot);
        left += full + BESIDE;
    }
    // (a hair of room, so the outer lines are not cut by the crop)
    plan.crop = Some((at(-0.2, bottom + 0.2), at(left - BESIDE + 0.2, 0.0)));
    Some((notes, lines))
}
