//! The tables on the sheet of an assembly, made again from the model with every change of it: the
//! bending schedule of the bars in its elements and the list of what is cast in them. Each is a
//! view of its own that shows nothing of the model (`schedule` in its presentation says which
//! table, of which group or element), so it stands on a sheet and moves there as any view.

use crate::document::{Align, Note, PlanView, NOTE_HEIGHT};
use bim_core::reinforcement::detailing::Detailing;
use bim_core::{Element, ElementId, Model, Shape};
use bim_library::bolt::{Bolt, Kind};
use openaec_ui::Language;
use std::collections::BTreeMap;

/// The height of a row, and the room before and after a text (millimetres on paper).
const ROW: f64 = 5.0;
const PAD: f64 = 1.5;
/// The height of the title (metres on paper).
const TITLE: f64 = 0.0035;

/// A row of the bending schedule: its element, its cells and its weight (kg).
pub type BarLine = (ElementId, [String; 10], f64);

/// The rows of the bending schedule: per row its element, its cells and its weight (kg). They are
/// marked 1, 2, 3 … through the project, and are the bars as the shop makes them: cut to the
/// length of their centre line round their bends, and one longer than the stock as the pieces that
/// lap (3a, 3b, …), by `rules` in the concrete of the element itself when it names one.
pub fn bar_rows(model: &Model, rules: &Detailing, words: &[&'static str; 22]) -> Vec<BarLine> {
    bar_rows_of(model.iter().filter_map(|e| Some((e, crate::element_props::bars_of(model, e)?.ok()?))), rules, words)
}

/// The elements of `model` with bars in them and the rows of those: as counted when they were
/// last shown, where `kept` is of the model as it is. (A cage is laid bar by bar to count it: of
/// a building with some hundreds of them that takes a second.)
pub fn counted_bars<'a>(model: &'a Model, kept: &'a crate::app::kinds::modeller::base::Kept) -> impl Iterator<Item = (&'a Element, std::borrow::Cow<'a, [bim_core::reinforcement::BarRow]>)> {
    // (elements held twice are told by their place: this goes through no element)
    let current = kept.model.as_ref() == Some(model);
    model.iter().filter_map(move |e| Some((e, match kept.shown.get(&e.id).filter(|_| current) {
        Some(Some(pieces)) => std::borrow::Cow::Borrowed(pieces.first()?.rows.as_slice()),
        _ => std::borrow::Cow::Owned(crate::element_props::bars_of(model, e)?.ok()?),
    })))
}

/// As `bar_rows`, from the bars counted already.
pub fn kept_bar_rows(model: &Model, kept: &crate::app::kinds::modeller::base::Kept, rules: &Detailing, words: &[&'static str; 22]) -> Vec<BarLine> {
    let rows = bar_rows_of(counted_bars(model, kept), rules, words);
    if suite_app::testing::active() {
        assert!(rows == bar_rows(model, rules, words), "the bars kept are those of the model");
    }
    rows
}

/// As `bar_rows`, of elements whose bars are counted already.
pub fn bar_rows_of<'a, R: AsRef<[bim_core::reinforcement::BarRow]>>(of: impl Iterator<Item = (&'a Element, R)>, rules: &Detailing, words: &[&'static str; 22]) -> Vec<BarLine> {
    use bim_core::reinforcement::{BarKind, BarShape};
    let mm = |v: f64| format!("{}", (v * 1000.0).round() as i64);
    let (mut rows, mut mark) = (Vec::new(), 0);
    for (e, bars) in of {
        let rules = rules.in_concrete(e.grade.as_deref());
        for bar in bars.as_ref() {
            mark += 1;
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
            // (of an area: with its name)
            let kind = sort.unwrap_or(kind);
            let kind = bar.area.and_then(|k| e.bar_areas.get(k)).map_or(kind.to_string(), |a| format!("{kind} {}", a.name));
            let (form, legs) = match bar.shape {
                BarShape::Straight => (words[16], None),
                BarShape::Stirrup(a, b) => (words[13], Some((a, b))),
                BarShape::Hoop(d) => (words[13], Some((d, d))),
                BarShape::Hairpin(a, b) => (words[18], Some((a, b))),
                BarShape::Starter(a, b) => (words[19], Some((a, b))),
            };
            let pieces = bar.pieces(&rules);
            for (k, (piece, count)) in pieces.iter().enumerate() {
                let marked = if pieces.len() > 1 { format!("{mark}{}", (b'a' + (k as u8).min(25)) as char) } else { mark.to_string() };
                let weight = piece.weight() * f64::from(*count);
                let cells = [
                    e.name.clone(),
                    marked,
                    kind.clone(),
                    mm(bar.diameter),
                    count.to_string(),
                    form.to_string(),
                    legs.map_or(String::new(), |(a, _)| mm(a)),
                    legs.map_or(String::new(), |(_, b)| mm(b)),
                    mm(piece.length()),
                    format!("{weight:.1}"),
                ];
                rows.push((e.id, cells, weight));
            }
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

/// The table view `plan` is, when it is one: its texts and its lines. Its crop is made as large as
/// the table, from the upper left corner at the origin. `bars` gives
/// the rows of the bending schedule, `said` what an element is, row by row.
pub fn assembly_table<'a>(model: &Model, bars: &dyn Fn() -> &'a [BarLine], plan: &mut PlanView, words: &[&'static str; 22], said: &dyn Fn(ElementId) -> Vec<[String; 2]>) -> Option<(Vec<Note>, Vec<[[f64; 2]; 2]>)> {
    let of = &plan.presentation["schedule"];
    let what = of["of"].as_str()?.to_string();
    // a part of the drawing of a framed element, no table
    if what == "element" && of["part"].is_string() {
        return None;
    }
    // of one element, or of those of a group
    let element = of["element"].as_u64().map(ElementId);
    let l = crate::app::widgets::standalone_language();
    let members = match element {
        Some(id) => vec![id],
        None => model.group(of["group"].as_u64()?).map(|g| g.members.clone()).unwrap_or_default(),
    };
    let (title, mut rows, numbers): (&str, Vec<Vec<String>>, &[usize]) = if what == "bars" {
        // by its mark first: that is what the labels in the plan say
        let own: Vec<_> = bars().iter().filter(|(id, ..)| members.contains(id)).cloned().collect();
        let total: f64 = own.iter().map(|r| r.2).sum();
        let mut rows = vec![vec![words[2], words[1], words[3], words[4], words[5], words[6], words[7], words[8], words[9], words[10]].into_iter().map(str::to_string).collect::<Vec<_>>()];
        rows.extend(own.into_iter().map(|(_, mut cells, _)| {
            cells.swap(0, 1);
            cells.to_vec()
        }));
        let mut last = vec![String::new(); 10];
        (last[1], last[9]) = (l.text("totaal", "total").to_string(), format!("{total:.1}"));
        rows.push(last);
        if element.is_some() {
            // the bars of one element: which one it is, is not said in every row
            for row in &mut rows {
                let was = row.remove(1);
                if row[0].is_empty() {
                    row[1] = was;
                }
            }
            (words[0], rows, &[2, 3, 5, 6, 7, 8])
        } else {
            (words[0], rows, &[3, 4, 6, 7, 8, 9])
        }
    } else if what == "element" {
        (l.text("Elementgegevens", "Element data"), element.map(said).unwrap_or_default().into_iter().map(|r| r.to_vec()).collect(), &[])
    } else {
        let mut rows = vec![[l.text("Soort", "Kind"), l.text("Aanduiding", "Designation"), l.text("Lengte (mm)", "Length (mm)"), l.text("Aantal", "Number"), l.text("In", "In")].map(str::to_string).to_vec()];
        rows.extend(cast_in_rows(model, &members, l));
        (l.text("Instortvoorzieningen", "Cast-in items"), rows, &[2, 3])
    };
    if rows.is_empty() || rows.len() == 1 && what != "element" {
        rows.push(vec![l.text("geen", "none").to_string()]);
    }
    Some(table_drawing(plan, title, &rows, numbers))
}

/// A table on view `plan`: `title` over `rows`, the first of them its headings, the columns in
/// `numbers` with their figures under each other. The crop is made as large as the table.
pub fn table_drawing(plan: &mut PlanView, title: &str, rows: &[Vec<String>], numbers: &[usize]) -> (Vec<Note>, Vec<[[f64; 2]; 2]>) {
    let face = crate::typeface::Face::default();
    let wide = |text: &str| f64::from(face.measure(text, (NOTE_HEIGHT * 10_000.0) as f32)) / 10.0;
    let columns = rows.first().map_or(0, Vec::len);
    let widths: Vec<f64> = (0..columns).map(|c| rows.iter().filter_map(|r| r.get(c)).map(|t| wide(t)).fold(0.0, f64::max) + 2.0 * PAD).collect();
    let edge: Vec<f64> = std::iter::once(0.0).chain(widths.iter().scan(0.0, |x, w| { *x += w; Some(*x) })).collect();
    let full = edge[columns];
    // millimetres on paper, down from the top, in metres of the drawing
    let unit = plan.scale / 1000.0;
    let at = |x: f64, y: f64| [x * unit, -y * unit];
    let note = |x: f64, y: f64, text: &str, size: f64, align: Align| Note { at: at(x, y), text: text.to_string(), size, align, angle: 0.0, level: false, ty: None, rule: None, face: face.clone() };
    let mut notes = vec![note(0.0, 5.0, title, TITLE, Align::Left)];
    let top = 8.0;
    let bottom = top + rows.len() as f64 * ROW;
    for (r, row) in rows.iter().enumerate() {
        let foot = top + (r + 1) as f64 * ROW - 1.4;
        for (c, text) in row.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
            // (figures stand under each other by their last)
            let (x, align) = if numbers.contains(&c) { (edge[c + 1] - PAD, Align::Right) } else { (edge[c] + PAD, Align::Left) };
            notes.push(note(x, foot, text, NOTE_HEIGHT, align));
        }
    }
    let mut lines: Vec<[[f64; 2]; 2]> = edge.iter().map(|x| [at(*x, top), at(*x, bottom)]).collect();
    lines.extend((0..=rows.len()).map(|r| top + r as f64 * ROW).map(|y| [at(0.0, y), at(full, y)]));
    // (a hair of room, so the outer lines are not cut by the crop)
    plan.crop = Some((at(-0.2, bottom + 0.2), at(full + 0.2, 0.0)));
    (notes, lines)
}
