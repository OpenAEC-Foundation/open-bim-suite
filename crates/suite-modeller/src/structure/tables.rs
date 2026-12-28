//! The tables on the sheet of an assembly, made again from the model with every change of it: the
//! bending schedule of the bars in its elements and the list of what is cast in them; what an
//! element is, on its own drawing; and that of the precast planks of a level on its laying plan.
//! Each is a view of its own that shows nothing of the model (`schedule` in its presentation says
//! which table, of which group, element or level), so it stands on a sheet and moves there as any
//! view.

use crate::document::{Align, Note, PlanView, NOTE_HEIGHT};
use bim_core::fabricated::Made;
use bim_core::reinforcement::detailing::Detailing;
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
    if suite_app::testing::compares() {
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

/// What the columns of the pile cap schedule are called.
pub fn cap_columns(l: Language) -> [&'static str; 9] {
    [
        l.text("Merk", "Mark"),
        l.text("Aantal", "Number"),
        l.text("Lengte (mm)", "Length (mm)"),
        l.text("Breedte (mm)", "Width (mm)"),
        l.text("Hoogte (mm)", "Height (mm)"),
        l.text("Onderkant", "Underside"),
        l.text("Sterkteklasse", "Grade"),
        l.text("Wapening", "Reinforcement"),
        l.text("Beton (m³)", "Concrete (m³)"),
    ]
}

/// The rows of the pile cap schedule: the equal caps together (the standing blocks with a basket
/// for reinforcement) under their mark, those without one last, the smallest first; and their
/// total. `level` says a height as the project does.
pub fn cap_rows(model: &Model, level: impl Fn(f64) -> String, l: Language) -> Vec<([String; 9], Vec<u64>)> {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    // (a mark by its letters and then its number: PO2 before PO10)
    let order = |mark: &str| {
        let letters = mark.trim_end_matches(|c: char| c.is_ascii_digit());
        (mark.is_empty(), letters.to_string(), mark[letters.len()..].parse::<u64>().unwrap_or(0))
    };
    let mut kinds: BTreeMap<_, (f64, Vec<u64>)> = BTreeMap::new();
    for e in model.iter() {
        let Some(bars) = e.reinforcement.filter(|r| r.basket && !e.is_pile()) else { continue };
        let Shape::Linear(line) = e.shape_in_project(&model.grid) else { continue };
        let Ok(profile) = line.profile.profile() else { continue };
        let (lo, hi) = profile.outer().iter().fold((glam::DVec2::INFINITY, glam::DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let (size, high) = (hi - lo, line.start.distance(line.end));
        let mark = e.mark.clone().unwrap_or_default();
        let key = (order(&mark), mm(size.max_element()), mm(size.min_element()), mm(high), mm(line.start.z.min(line.end.z)), mark, e.grade.clone().unwrap_or_default(), crate::app::common::bars::bars_text(&bars));
        let (volume, of) = kinds.entry(key).or_default();
        *volume += profile.area() * high;
        of.push(e.id.0);
    }
    let all: (usize, f64) = kinds.values().fold((0, 0.0), |(n, v), (volume, of)| (n + of.len(), v + volume));
    let mut rows: Vec<([String; 9], Vec<u64>)> = kinds
        .into_iter()
        .map(|((_, long, wide, high, foot, mark, grade, bars), (volume, of))| {
            ([mark, of.len().to_string(), long.to_string(), wide.to_string(), high.to_string(), level(foot as f64 / 1000.0), grade, bars, format!("{volume:.1}")], of)
        })
        .collect();
    if rows.len() > 1 {
        let mut last: [String; 9] = Default::default();
        (last[0], last[1], last[8]) = (l.text("totaal", "total").to_string(), all.0.to_string(), format!("{:.1}", all.1));
        rows.push((last, Vec::new()));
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
    let with = |count: usize, standard: &str| if count == 0 || standard.is_empty() { String::new() } else { format!("{count} × {standard}") };
    let mut all = 0.0;
    let mut rows: Vec<([String; 9], Vec<u64>)> = kinds
        .into_values()
        .map(|(b, count, of)| {
            all += b.weight() * count as f64;
            let what = match b.kind {
                Kind::Anchor => l.text("ankerstaaf", "anchor rod"),
                Kind::Blind => l.text("blindbout", "blind bolt"),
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

/// What the columns of the schedule of plates and welds are called.
pub fn plate_columns(l: Language) -> [&'static str; 8] {
    [
        l.text("Aantal", "Number"),
        l.text("Onderdeel", "Part"),
        l.text("Maat (mm)", "Size (mm)"),
        l.text("Materiaal", "Material"),
        l.text("Lengte (m)", "Length (m)"),
        l.text("Verbindingen", "Connections"),
        l.text("Per stuk (kg)", "Each (kg)"),
        l.text("Gewicht (kg)", "Weight (kg)"),
    ]
}

/// The rows of the schedule of plates and welds: the equal plates of the connections (their ids
/// and what is made for them) together, then the welds per throat with the length of them all,
/// each with the connections it is in; and the weight of all.
pub fn plate_rows<'a>(connections: impl Iterator<Item = (u64, &'a [Made])>, l: Language) -> Vec<([String; 8], Vec<u64>)> {
    let mm = |v: f64| (v * 1000.0).round() as i64;
    // what it is, its material and its size, the thinnest first; how many, what it weighs, how
    // long it is and where it is
    type Key<'a> = (u8, &'a str, i64, i64, i64);
    let mut kinds: BTreeMap<Key, (usize, f64, f64, Vec<u64>)> = BTreeMap::new();
    for (id, made) in connections {
        for m in made {
            let (key, kg, long) = match m {
                Made::Plate { size: [a, b, t], weight, material } => ((0, material.as_str(), mm(*t), mm(*a), mm(*b)), *weight, 0.0),
                Made::Shaped { size: [a, b, t], weight, material } => ((1, material.as_str(), mm(*t), mm(*a), mm(*b)), *weight, 0.0),
                // (a throat to a tenth of a millimetre)
                Made::Weld { throat, length } => ((2, "", (throat * 1e4).round() as i64, 0, 0), throat * throat * length * 7850.0, *length),
            };
            let (count, weight, metres, of) = kinds.entry(key).or_default();
            *count += 1;
            *weight += kg;
            *metres += long;
            if of.last() != Some(&id) {
                of.push(id);
            }
        }
    }
    let mut all = 0.0;
    let mut rows: Vec<([String; 8], Vec<u64>)> = kinds
        .into_iter()
        .map(|((kind, material, thick, a, b), (count, weight, metres, of))| {
            all += weight;
            let (what, size) = match kind {
                0 => (l.text("plaat", "plate"), format!("{a} × {b} × {thick}")),
                1 => (l.text("gevormd deel", "shaped part"), format!("{a} × {b} × {thick}")),
                _ => (l.text("hoeklas", "fillet weld"), format!("a = {}", thick as f64 / 10.0)),
            };
            let cells = [
                count.to_string(),
                what.to_string(),
                size,
                if material == "aluminium" { l.text("aluminium", "aluminium") } else { l.text("staal", "steel") }.to_string(),
                if kind == 2 { format!("{metres:.2}") } else { String::new() },
                of.len().to_string(),
                if kind == 2 { String::new() } else { format!("{:.2}", weight / count as f64) },
                format!("{weight:.1}"),
            ];
            (cells, of)
        })
        .collect();
    if rows.len() > 1 {
        let mut last: [String; 8] = Default::default();
        (last[1], last[7]) = (l.text("totaal", "total").to_string(), format!("{all:.1}"));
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
        covers[k].extend(e.bar_covers().into_iter().map(|c| (c * 1000.0).round() as i64));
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

/// What schedule `s` says, its columns' names first: a cell for every column.
fn schedule_cells(s: &crate::model::Schedule) -> Vec<Vec<String>> {
    let cells = |row: &crate::model::ScheduleRow| (0..s.columns.len()).map(|c| row.cells.get(c).cloned().flatten().unwrap_or_default()).collect();
    std::iter::once(s.columns.clone()).chain(s.rows.iter().map(cells)).collect()
}

/// The columns of `rows` (their names first) that hold figures alone.
fn figures(rows: &[Vec<String>]) -> Vec<usize> {
    let figure = |t: &str| crate::document::typed_number(t).is_some();
    (0..rows.first().map_or(0, Vec::len)).filter(|c| {
        let mut said = rows[1..].iter().map(|r| r[*c].as_str()).filter(|t| !t.is_empty()).peekable();
        said.peek().is_some() && said.all(figure)
    }).collect()
}

/// The table view `plan` is, when it is one: its texts and its lines; `listed` is the schedule it
/// lists, `bars` gives the rows of the bending schedule of the whole project, `planks` gives the title and the rows of the precast planks of a level, `said` what an element is, row by row. A table higher
/// than its view says it may be (`table_high`, millimetres on paper) goes on beside itself, under
/// the same heads. Its crop is made as large as the table, from the upper left corner at the origin.
#[allow(clippy::too_many_arguments)]
pub fn assembly_table<'a>(model: &Model, bars: &dyn Fn() -> &'a [BarLine], rules: &Detailing, plan: &mut PlanView, words: &[&'static str; 22], said: &dyn Fn(ElementId) -> Vec<[String; 2]>, planks: impl Fn(&str) -> (&'static str, Vec<Vec<String>>), listed: Option<&crate::model::Schedule>, zero: Option<f64>) -> Option<(Vec<Note>, Vec<[[f64; 2]; 2]>)> {
    let of = &plan.presentation["schedule"].clone();
    let (what, group, level) = (of["of"].as_str()?.to_string(), of["group"].as_u64(), of["level"].as_str().map(str::to_string));
    // a part of the drawing of a framed element, no table
    if what == "element" && of["part"].is_string() {
        return None;
    }
    // of one element, of those of a group, or of a level
    let element = of["element"].as_u64().map(ElementId);
    if group.is_none() && level.is_none() && element.is_none() && what != "list" {
        return None;
    }
    let l = crate::app::widgets::standalone_language();
    let members = match element {
        Some(id) => vec![id],
        None => group.and_then(|g| model.group(g)).map(|g| g.members.clone()).unwrap_or_default(),
    };
    let own_numbers: Vec<usize>;
    let (title, mut rows, numbers): (&str, Vec<Vec<String>>, &[usize]) = if what == "list" {
        // one of the schedules as it is listed: (one that is gone leaves its name)
        let rows = listed.map(schedule_cells).unwrap_or_default();
        own_numbers = figures(&rows);
        (listed.map_or(of["name"].as_str().unwrap_or_default(), |s| &s.title), rows, &own_numbers)
    } else if let ("planks", Some(level)) = (what.as_str(), &level) {
        let (title, rows) = planks(level);
        (title, rows, &[2, 3, 4, 5, 6])
    } else if what == "notes" {
        let own: Vec<String> = of["lines"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).map(str::to_string).collect();
        (l.text("Algemene opmerkingen", "General notes"), general_rows(model, zero, &own, l), &[])
    } else if what == "bars" {
        // by its mark first: that is what the labels in the plan say
        let own: Vec<_> = match element.and_then(|id| model.get(id)).filter(|e| e.mark.is_some()) {
            // the sheet of a piece with a mark: its own bars, counted from 1
            Some(e) => bar_rows_of(crate::element_props::bars_of(model, e).and_then(|b| b.ok()).map(|b| (e, b)).into_iter(), rules, words),
            None => bars().iter().filter(|(id, ..)| members.contains(id)).cloned().collect(),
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
    let mut lines: Vec<[[f64; 2]; 2]> = Vec::new();
    let top = 8.0;
    // the heads and at least one row under them
    let high = plan.presentation["table_high"].as_str().and_then(crate::document::typed_number).filter(|h| *h > 0.0);
    let most = high.map_or(usize::MAX, |high| (((high - top) / ROW).floor() as usize).max(2) - 1);
    let mut parts: Vec<&[Vec<String>]> = rows[1..].chunks(most.min(rows.len())).collect();
    if parts.is_empty() {
        parts.push(&[]);
    }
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
    (notes, lines)
}
