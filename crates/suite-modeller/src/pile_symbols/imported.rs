//! Recover plan symbols as references to imported model elements. Drawing and
//! model coordinates can differ slightly due to rounding of paper coordinates.
use crate::document::{Align, Fill, Note, PlanView, SymbolHit, TagTarget};
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Line = [[f64; 2]; 2];

pub(crate) struct Head {
    id: u64,
    centre: DVec2,
    radius: f64,
}

pub(crate) fn from_scene(model: &crate::model::Model) -> BTreeMap<String, Head> {
    let mut result = BTreeMap::new();
    let mut ambiguous = BTreeSet::new();
    for (&id, raw) in &model.props {
        // (read whole only where a pile can be: a scene has many elements)
        if !["Pile", "pile", "Paal", "paal", "PILE", "PAAL"].iter().any(|word| raw.contains(word)) {
            continue;
        }
        let props = model.element_props(id);
        let field = |key: &str| {
            props
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        // (a file that knows no classes says it by the category and the name of the type)
        let by_type = || crate::scene::members::SourceType::read(&props).is_some_and(|t| t.role == Some(bim_library::LinearRole::Pile));
        if !props.iter().any(|(_, v)| v == "IfcPile") && !by_type() {
            continue;
        }
        let Some(source) = field("SourceElementId").or_else(|| field("Id")) else {
            continue;
        };
        let key = format!("{}:{}", field("SourceDocument").unwrap_or(""), source);
        let Some(b) = model.element_bounds(id) else {
            continue;
        };
        let [x, y, _] = b.center();
        let [w, h, _] = b.size();
        if w <= 0. || h <= 0. {
            continue;
        }
        let head = Head {
            id,
            centre: DVec2::new(x.into(), y.into()),
            radius: f64::from(w.max(h)) * 0.5,
        };
        if result.insert(key.clone(), head).is_some() {
            ambiguous.insert(key);
        }
    }
    for key in ambiguous {
        result.remove(&key);
    }
    result
}

#[derive(Serialize, Deserialize)]
struct Symbol {
    owner: String,
    round: bool,
    color: [u8; 3],
    label: String,
    size: f64,
    offset: [f64; 2],
    font: Option<serde_json::Value>,
    #[serde(default)]
    angle: f64,
    #[serde(default)]
    align: String,
    /// The strokes and regions of the file itself; without them the symbol is drawn from the pile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drawn: Option<Drawn>,
}

/// A symbol as the file draws it, measured from the head of its pile.
#[derive(Serialize, Deserialize)]
struct Drawn {
    lines: Vec<Line>,
    fills: Vec<(DrawnColor, Vec<Vec<[f64; 2]>>)>,
    /// So many of the lines, their colour and their width; none where the file names no pens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pens: Vec<(usize, DrawnColor, f64)>,
}

type DrawnColor = [u8; 3];

/// Takes the symbols of piles out of the loose linework of a plan as they are drawn: a cross
/// whose middle is the head of a pile, with the strokes drawn in one run with it that stay
/// within the pile, the regions there and the number beside it. What looks otherwise stays loose.
fn take_drawn(plan: &mut PlanView, heads: &BTreeMap<String, Head>) -> Option<Vec<Symbol>> {
    // the strokes that can be an arm of a cross, by the head they have their middle on
    let mut arms: BTreeMap<&str, Vec<(usize, DVec2)>> = BTreeMap::new();
    let longest = heads.values().fold(0.0, |most: f64, h| most.max(h.radius)) * 6.0;
    for (i, line) in plan.lines.iter().enumerate() {
        let [a, b] = line.map(DVec2::from);
        let (length, middle) = (a.distance(b), (a + b) * 0.5);
        if length <= 0.0 || length > longest {
            continue;
        }
        for (owner, head) in heads {
            let r = head.radius;
            if (2.4 * r..=6.0 * r).contains(&length) && middle.distance(head.centre) <= r * 0.1 {
                arms.entry(owner).or_default().push((i, b - a));
            }
        }
    }
    let (mut strokes, mut fills, mut notes) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut symbols = Vec::new();
    for (owner, arms) in arms {
        let head = &heads[owner];
        let (centre, r) = (head.centre, head.radius);
        // (two piles on one spot: whose symbol it is cannot be told)
        if heads.values().any(|other| other.id != head.id && other.centre.distance(centre) < r * 0.2) {
            continue;
        }
        let crosses = |&(i, d): &(usize, DVec2)| {
            arms.iter().any(|&(j, e)| i != j && d.dot(e).abs() < 0.01 * d.length() * e.length() && (d.length() - e.length()).abs() < 0.1 * r)
        };
        let cross: BTreeSet<usize> = arms.iter().filter(|a| crosses(a)).map(|(i, _)| *i).collect();
        let Some(&first) = cross.first() else { continue };
        let within = |q: &[f64; 2]| (DVec2::from(*q) - centre).abs().max_element() <= r * 1.04;
        let belongs = |i: usize| cross.contains(&i) || plan.lines[i].iter().all(within);
        let start = (0..first).rev().take_while(|i| belongs(*i)).last().unwrap_or(first);
        let end = (first..plan.lines.len()).take_while(|i| belongs(*i)).last().unwrap_or(first) + 1;
        // (the grid can cross on a pile as well: that is no symbol of it)
        if (start..end).filter(|i| cross.contains(i)).count() < 2 || (start..end).all(|i| cross.contains(&i)) {
            continue;
        }
        let cut = |s: &crate::document::Shape| {
            let inside = (s.first..s.first + s.count).filter(|i| (start..end).contains(i)).count();
            inside > 0 && (inside < s.count || s.kind.fills())
        };
        if plan.shapes.iter().any(cut) || (start..end).any(|i| plan.line_types.get(i).is_some_and(Option::is_some) || strokes.contains(&i)) {
            continue;
        }
        let regions: Vec<usize> = (0..plan.fills.len())
            .filter(|i| !fills.contains(i) && !plan.fills[*i].loops.is_empty() && plan.fills[*i].loops.iter().flatten().all(within))
            .collect();
        let away = |n: &Note, from: DVec2| DVec2::from(n.at).distance(from);
        let number = plan.notes.iter().enumerate()
            .filter(|(i, n)| {
                !notes.contains(i) && n.ty.is_none() && n.rule.is_none() && !n.level && n.text.len() <= 10
                    && n.text.starts_with(|c: char| c.is_ascii_digit())
                    && n.text.chars().all(char::is_alphanumeric)
                    && away(n, centre) < r + plan.scale * 0.007
                    && !heads.values().any(|other| away(n, other.centre) < away(n, centre))
            })
            .min_by(|a, b| away(a.1, centre).total_cmp(&away(b.1, centre)))
            .map(|(_, n)| n.clone());
        if let Some(number) = &number {
            // (a file can write the same number twice on one spot)
            notes.extend(plan.notes.iter().enumerate().filter(|(_, n)| n.text == number.text && away(n, number.at.into()) < 0.001).map(|(i, _)| i));
        }
        let from_head = |q: &[f64; 2]| (DVec2::from(*q) - centre).to_array().map(|x| (x * 1e6).round() / 1e6);
        symbols.push(Symbol {
            owner: owner.to_string(),
            round: false,
            color: [0; 3],
            label: number.as_ref().map(|n| n.text.clone()).unwrap_or_default(),
            size: number.as_ref().map_or(0.0, |n| n.size),
            font: number.as_ref().and_then(|n| n.face.to_json()),
            offset: number.as_ref().map_or([0.0; 2], |n| from_head(&n.at)),
            angle: number.as_ref().map_or(0.0, |n| n.angle),
            align: number.as_ref().map(|n| n.align.key().to_string()).unwrap_or_default(),
            drawn: Some(Drawn {
                lines: plan.lines[start..end].iter().map(|l| [from_head(&l[0]), from_head(&l[1])]).collect(),
                fills: regions.iter().map(|i| (plan.fills[*i].color, plan.fills[*i].loops.iter().map(|ring| ring.iter().map(from_head).collect()).collect())).collect(),
                pens: pens_of(plan, start..end),
            }),
        });
        strokes.extend(start..end);
        fills.extend(regions);
    }
    if symbols.is_empty() {
        return None;
    }
    super::migrate::remove_graphics(plan, strokes, fills, notes)?;
    Some(symbols)
}

/// The pens of a run of the detail lines of a plan: so many lines, their colour and width.
fn pens_of(plan: &PlanView, run: std::ops::Range<usize>) -> Vec<(usize, DrawnColor, f64)> {
    let mut starts: Vec<(usize, DrawnColor, f64)> = plan.presentation["pens"].as_array().into_iter().flatten()
        .filter_map(|p| serde_json::from_value(p.clone()).ok()).collect();
    if starts.is_empty() {
        return Vec::new();
    }
    starts.sort_by_key(|p| p.0);
    let mut out: Vec<(usize, DrawnColor, f64)> = Vec::new();
    for i in run {
        let (color, width) = starts.iter().rev().find(|p| p.0 <= i).map_or(([0; 3], 0.18), |p| (p.1, p.2));
        match out.last_mut().filter(|p| p.1 == color && p.2 == width) {
            Some(last) => last.0 += 1,
            None => out.push((1, color, width)),
        }
    }
    out
}

pub(crate) fn bind_offset(plan: &mut PlanView, note: &mut Note, index: usize, key: String) {
    if let Ok(offset) =
        serde_json::from_value::<[f64; 2]>(plan.presentation["tagOffsets"][key.as_str()].clone())
    {
        note.at = (DVec2::from(note.at) + DVec2::from(offset)).to_array();
    }
    plan.tag_targets.push((index, TagTarget::Offset(key)));
}

fn recover(plan: &mut PlanView, heads: &BTreeMap<String, Head>) -> Option<Vec<Symbol>> {
    let mut strokes = BTreeSet::new();
    let mut fills = BTreeSet::new();
    let mut notes = BTreeSet::new();
    let mut symbols = Vec::new();
    for (owner, head) in heads {
        let r = head.radius;
        let tolerance = (plan.scale * 0.00045).min(r * 0.4);
        let mut axes = [None, None];
        for (i, l) in plan.lines.iter().enumerate() {
            let [a, b] = l.map(DVec2::from);
            if ((a - b).length() - 4. * r).abs() > tolerance
                || ((a + b) * 0.5).distance(head.centre) > tolerance
            {
                continue;
            }
            for k in 0..2 {
                if (a[k] - b[k]).abs() < 0.004 {
                    axes[k] = Some((i, a[k]));
                }
            }
        }
        let [Some((v, x)), Some((h, y))] = axes else {
            continue;
        };
        let centre = DVec2::new(x, y);
        if heads
            .values()
            .any(|other| other.id != head.id && other.centre.distance(centre) < tolerance)
        {
            continue;
        }
        let Some((n, note)) = plan
            .notes
            .iter()
            .enumerate()
            .filter(|(i, n)| {
                !notes.contains(i)
                    && n.text.starts_with(|c: char| c.is_ascii_digit())
                    && n.text.len() <= 10
                    && n.text.chars().all(|c| c.is_alphanumeric())
            })
            .map(|pair| (DVec2::from(pair.1.at).distance(centre), pair))
            .filter(|(d, _)| *d < r + plan.scale * 0.007)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p)
        else {
            continue;
        };
        let mut circle = Vec::new();
        let mut square = Vec::new();
        for (i, line) in plan.lines.iter().enumerate() {
            let [a, b] = line.map(|p| DVec2::from(p) - centre);
            if (a.length() - r).abs() < 0.005
                && (b.length() - r).abs() < 0.005
                && a.distance(b) < r * 0.65
            {
                circle.push(i);
            }
            if (0..2).any(|k| {
                (a[k] - b[k]).abs() < 0.003
                    && (a[k].abs() - r).abs() < 0.004
                    && a[1 - k].abs().max(b[1 - k].abs()) <= r + 0.004
                    && a.distance(b) > r * 0.85
            }) {
                square.push(i);
            }
        }
        let round = circle.len() >= 12;
        if !round && square.len() < 4 {
            continue;
        }
        let regions: Vec<_> = plan
            .fills
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.loops.len() == 1
                    && !f.loops[0].is_empty()
                    && f.loops[0]
                        .iter()
                        .all(|q| (DVec2::from(*q) - centre).abs().max_element() <= r + 0.005)
                    && f.loops[0]
                        .iter()
                        .any(|q| (DVec2::from(*q) - centre).abs().max_element() > r * 0.85)
            })
            .collect();
        let Some((_, region)) = regions.first() else {
            continue;
        };
        if regions.iter().any(|(_, f)| f.color != region.color) {
            continue;
        }
        let color = region.color;
        fills.extend(regions.iter().map(|(i, _)| *i));
        strokes.extend([v, h]);
        strokes.extend(if round { circle } else { square });
        notes.insert(n);
        symbols.push(Symbol {
            owner: owner.clone(),
            round,
            color,
            label: note.text.clone(),
            size: note.size,
            font: note.face.to_json(),
            offset: (DVec2::from(note.at) - head.centre).to_array(),
            angle: 0.0,
            align: String::new(),
            drawn: None,
        });
    }
    if symbols.is_empty() {
        return None;
    }
    super::migrate::remove_graphics(plan, strokes, fills, notes)?;
    Some(symbols)
}

pub(crate) fn project_symbols(
    plan: &mut PlanView,
    heads: &BTreeMap<String, Head>,
    model: &crate::model::Model,
    notes: &mut Vec<Note>,
    lines: &mut Vec<Line>,
) {
    let symbols = if let Some(value) = plan.presentation.get("pileGraphics") {
        let Ok(symbols) = serde_json::from_value::<Vec<Symbol>>(value.clone()) else {
            return;
        };
        symbols
    } else {
        if heads.is_empty() {
            return;
        }
        let known = if plan.kind.looks_up() && !plan.marks_piles() && plan.presentation.get("origin").is_some() { recover(plan, heads) } else { None };
        let Some(symbols) = known.or_else(|| take_drawn(plan, heads)) else {
            return;
        };
        plan.presentation["pileGraphics"] = serde_json::json!(&symbols);
        symbols
    };
    // (the pens of a plan count from the first line it draws by itself: with pens these go first)
    let penned = plan.office_symbol_lines == 0 && plan.symbol_pens.is_empty() && symbols.iter().any(|s| s.drawn.as_ref().is_some_and(|d| !d.pens.is_empty()));
    let (others, hits) = if penned { (std::mem::take(lines), plan.symbol_hits.len()) } else { (Vec::new(), 0) };
    for symbol in symbols {
        let Some(head) = heads.get(&symbol.owner) else {
            continue;
        };
        // (drawn from the pile already)
        if plan.symbol_hits.iter().any(|hit| hit.element == head.id) {
            continue;
        }
        if plan
            .hidden
            .contains(&crate::units::UnitKey::Element(model.element_key(head.id)))
        {
            continue;
        }
        let c = head.centre;
        let r = head.radius;
        let start = lines.len();
        if let Some(drawn) = &symbol.drawn {
            let at = |q: &[f64; 2]| (c + DVec2::from(*q)).to_array();
            plan.symbol_fills.extend(drawn.fills.iter().map(|(color, loops)| Fill {
                loops: loops.iter().map(|ring| ring.iter().map(at).collect()).collect(),
                color: *color,
            }));
            lines.extend(drawn.lines.iter().map(|l| [at(&l[0]), at(&l[1])]));
            if penned {
                let named: usize = drawn.pens.iter().map(|p| p.0).sum();
                plan.symbol_pens.extend(drawn.pens.iter().copied());
                plan.symbol_pens.extend(drawn.lines.len().checked_sub(named).filter(|n| *n > 0).map(|n| (n, [0; 3], 0.18)));
            }
        } else {
        let p = |x, y| (c + DVec2::new(x, y) * r).to_array();
        let ring = if symbol.round {
            (0..96)
                .map(|i| {
                    (c + DVec2::from_angle(i as f64 * std::f64::consts::TAU / 96.) * r).to_array()
                })
                .collect::<Vec<_>>()
        } else {
            vec![p(-1., -1.), p(1., -1.), p(1., 1.), p(-1., 1.)]
        };
        let fill = if symbol.round {
            ring[36..=84].to_vec()
        } else {
            vec![p(0., 0.), p(1., 0.), p(1., 1.), p(0., 1.)]
        };
        plan.symbol_fills.push(Fill {
            loops: vec![fill],
            color: symbol.color,
        });
        lines.extend(
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(&a, &b)| [a, b]),
        );
        lines.extend([[p(-2., 0.), p(2., 0.)], [p(0., -2.), p(0., 2.)]]);
        }
        plan.symbol_hits.push(SymbolHit {
            element: head.id,
            centre: c.to_array(),
            radius: r,
            lines: start..lines.len(),
        });
        if symbol.label.is_empty() {
            continue;
        }
        let mut note = Note {
            at: (c + DVec2::from(symbol.offset)).to_array(),
            text: symbol.label,
            size: symbol.size,
            align: Align::from_key(&symbol.align).unwrap_or_default(),
            angle: symbol.angle,
            face: crate::typeface::Face::from_json(symbol.font.as_ref()),
            level: false,
            ty: None, rule: None,
        };
        bind_offset(
            plan,
            &mut note,
            notes.len(),
            format!("pile.{}", symbol.owner),
        );
        notes.push(note);
    }
    if penned {
        let own = lines.len();
        for hit in &mut plan.symbol_hits[..hits] {
            hit.lines = hit.lines.start + own..hit.lines.end + own;
        }
        lines.extend(others);
    }
}

/// Bind an imported profile tag only when its wording, direction and
/// proximity identify one beam. Free text remains independently editable.
#[derive(Serialize, Deserialize)]
struct MemberLabel {
    id: u64,
    offset: [f64; 2],
    angle: f64,
    size: f64,
    font: Option<serde_json::Value>,
}

pub(crate) fn member_labels(
    plan: &mut PlanView,
    model: &bim_core::Model,
    source: Option<u32>,
    notes: &mut Vec<Note>,
) {
    if plan.presentation.get("origin").is_none() {
        return;
    }
    let beams: BTreeMap<_, _> = model
        .iter()
        .filter_map(|e| {
            if e.source.is_none() || e.linear_kind() != Some(bim_core::LinearKind::Beam) {
                return None;
            }
            let bim_core::Shape::Linear(axis) = e.shape_in_project(&model.grid) else {
                return None;
            };
            Some((e.id.0, axis))
        })
        .collect();
    if beams.is_empty() {
        return;
    }
    let labels = if let Some(value) = plan.presentation.get("memberLabels") {
        let Ok(items) = serde_json::from_value::<Vec<MemberLabel>>(value.clone()) else {
            return;
        };
        items
    } else {
        let mut labels = Vec::new();
        plan.notes.retain(|n| {
            if n.align != Align::Left || n.level || n.ty.is_some() || n.text.is_empty() {
                return true;
            }
            let at = DVec2::from(n.at);
            let dir = DVec2::from_angle(n.angle);
            let mut candidates = beams.iter().filter(|(_, l)| {
                let a = l.start.truncate();
                let d = l.end.truncate() - a;
                let unit = d.normalize_or_zero();
                let projected = (at - a).dot(unit);
                let reach = plan.scale * 0.012;
                dir.dot(unit).abs() > 0.999
                    && (at - a).perp_dot(unit).abs() < reach
                    && projected >= -reach
                    && projected <= d.length() + reach
                    && n.text.trim() == l.profile.name()
            });
            let Some((&id, l)) = candidates.next() else {
                return true;
            };
            if candidates.next().is_some() {
                return true;
            }
            let middle = ((l.start + l.end) * 0.5).truncate();
            labels.push(MemberLabel {
                id,
                offset: (at - middle).to_array(),
                angle: n.angle,
                size: n.size,
                font: n.face.to_json(),
            });
            false
        });
        if labels.is_empty() {
            return;
        }
        plan.presentation["memberLabels"] = serde_json::json!(&labels);
        labels
    };
    for (i, label) in labels.into_iter().enumerate() {
        let Some(l) = beams.get(&label.id) else {
            continue;
        };
        if plan.layers.get("IfcBeam") == Some(&false)
            || source.is_some_and(|model| {
                plan.hidden
                    .contains(&crate::units::UnitKey::Element(crate::model::ElementKey {
                        model,
                        source: label.id,
                    }))
            })
        {
            continue;
        }
        let mut note = Note {
            at: (((l.start + l.end) * 0.5).truncate() + DVec2::from(label.offset)).to_array(),
            text: l.profile.name(),
            size: label.size,
            angle: label.angle,
            align: Align::Left,
            face: crate::typeface::Face::from_json(label.font.as_ref()),
            level: false,
            ty: None, rule: None,
        };
        bind_offset(
            plan,
            &mut note,
            notes.len(),
            format!("profile.{}.{}", label.id, i),
        );
        notes.push(note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Document, PlanKind, ShapeKind};

    /// A plan with two symbols a file drew: a square with two of its quarters filled and a
    /// round one, each with its number, on a crossing of the grid and beside loose linework.
    fn plan(kind: PlanKind) -> (Document, String, BTreeMap<String, Head>) {
        let mut doc = Document::default();
        doc.add_level("A", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let view = doc.add_plan_of(&level, kind, "Piles").unwrap();
        let heads = BTreeMap::from([
            ("f:1".to_string(), Head { id: 11, centre: DVec2::ZERO, radius: 0.125 }),
            ("f:2".to_string(), Head { id: 12, centre: DVec2::new(3.0, 0.0), radius: 0.1 }),
            ("f:3".to_string(), Head { id: 13, centre: DVec2::new(6.0, 0.0), radius: 0.125 }),
        ]);
        doc.set_plan_tags(|p| {
            let cross = |p: &mut PlanView, x: f64, a: f64| p.lines.extend([[[x - a, 0.0], [x + a, 0.0]], [[x, a], [x, -a]]]);
            // the grid, crossing on the third pile as well
            p.lines.extend([[[-1.0, 0.0], [9.0, 0.0]], [[5.75, 0.0], [6.25, 0.0]], [[6.0, -0.25], [6.0, 0.25]], [[0.0, 5.0], [0.0, 6.0]]]);
            let b = 0.125;
            let corners = [[-b, -b], [b, -b], [b, b], [-b, b]];
            for _ in 0..2 {
                p.lines.extend((0..4).map(|i| [corners[i], corners[(i + 1) % 4]]));
                cross(p, 0.0, 0.25);
            }
            let first = p.lines.len();
            let ring = |i: usize| (DVec2::new(3.0, 0.0) + DVec2::from_angle(i as f64 / 24.0 * std::f64::consts::TAU) * 0.1).to_array();
            p.lines.extend((0..24).map(|i| [ring(i), ring(i + 1)]));
            p.shapes.push(crate::document::Shape { kind: ShapeKind::Circle, first, count: 24 });
            cross(p, 3.0, 0.2);
            // a dash of the grid within the first pile, but not drawn with it
            p.lines.push([[0.0, 0.05], [0.0, -0.05]]);
            p.fills.push(Fill { loops: vec![vec![[0.0, 0.0], [b, 0.0], [b, b], [0.0, b]]], color: [41, 49, 51] });
            p.fills.push(Fill { loops: vec![vec![[-b, -b], [0.0, -b], [0.0, 0.0], [-b, 0.0]]], color: [41, 49, 51] });
            p.fills.push(Fill { loops: vec![vec![[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0]]], color: [200; 3] });
            for (at, text) in [([0.19, 0.16], "24"), ([0.19, 0.16], "24"), ([3.1, 0.1], "108"), ([0.2, -0.3], "NAP"), ([1.5, -0.4], "1780")] {
                p.notes.push(Note { at, text: text.into(), size: 0.0025, align: Align::Center, angle: 0.2, level: false, ty: None, rule: None, face: Default::default() });
            }
            (vec![], vec![])
        });
        (doc, view, heads)
    }

    fn project(doc: &mut Document, heads: &BTreeMap<String, Head>, before: &[Line]) {
        let model = crate::model::Model::new("house.rvt".into(), "Revit", Vec::new());
        doc.set_plan_tags(|p| {
            let (mut notes, mut lines) = (Vec::new(), before.to_vec());
            project_symbols(p, heads, &model, &mut notes, &mut lines);
            (notes, lines)
        });
    }

    #[test]
    fn a_symbol_of_a_file_is_one_whole_that_goes_with_its_pile() {
        for kind in [PlanKind::StructuralUp, PlanKind::Structural] {
            let (mut doc, view, mut heads) = plan(kind);
            let drawn = doc.plan(&view).unwrap().lines.clone();
            project(&mut doc, &heads, &[]);
            let p = doc.plan(&view).unwrap();
            // the grid and what is no symbol stay loose, and the grid crossing on a pile is none
            assert_eq!(p.lines.len(), 5);
            assert_eq!(p.notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["NAP", "1780"]);
            assert_eq!((p.fills.len(), p.shapes.len()), (1, 0));
            // and the symbols are drawn as the file has them, each held by its pile
            assert_eq!(p.symbol_hits.iter().map(|h| (h.element, h.lines.clone())).collect::<Vec<_>>(), [(11, 0..12), (12, 12..38)]);
            assert_eq!(p.symbol_fills.len(), 2);
            for (a, b) in p.symbols.iter().zip(&drawn[4..42]) {
                assert!((0..2).all(|i| DVec2::from(a[i]).distance(b[i].into()) < 1e-5));
            }
            assert_eq!(p.tags.iter().map(|n| (n.text.as_str(), n.align, n.angle)).collect::<Vec<_>>(), [("24", Align::Center, 0.2), ("108", Align::Center, 0.2)]);
            // moved with the pile, gone with it, and the same when it is made again
            heads.get_mut("f:1").unwrap().centre = DVec2::new(1.0, 2.0);
            heads.remove("f:2");
            project(&mut doc, &heads, &[]);
            let p = doc.plan(&view).unwrap();
            assert_eq!((p.lines.len(), p.symbols.len(), p.symbol_hits.len()), (5, 12, 1));
            assert_eq!(p.symbols[0], [[0.875, 1.875], [1.125, 1.875]]);
            assert!(DVec2::from(p.tags[0].at).distance(DVec2::new(1.19, 2.16)) < 1e-6);
        }
    }

    /// The piles of a file that knows no IFC classes are found by their category and type, and a
    /// foundation of another kind is none.
    #[test]
    fn the_piles_of_a_file_without_classes_are_found() {
        let props = |id: u64, family: &str| (id, serde_json::json!({ "category": "Structural foundations", "class": "FamilyInstance",
            "family": family, "type": "Type 1", "SourceDocument": "doc", "SourceElementId": id.to_string() }).to_string());
        let layer = crate::model::Layer {
            name: "Structural foundations".into(),
            positions: vec![1.0, 2.0, -3.0, 1.5, 2.0, -3.0, 1.5, 2.5, -1.0, 6.0, 2.0, -3.0, 6.5, 2.0, -3.0, 6.5, 2.5, -1.0],
            normals: [0.0, 0.0, 1.0].repeat(6),
            indices: (0..6).collect(),
            elements: vec![(21, 0, 3), (22, 3, 3)],
            props: vec![props(21, "NL_funderingspaal"), props(22, "NL_poer")],
            ..Default::default()
        };
        let model = crate::model::Model::new("house.rvt".into(), "Revit", vec![layer]);
        let heads = from_scene(&model);
        assert_eq!(heads.keys().collect::<Vec<_>>(), ["doc:21"]);
        let head = &heads["doc:21"];
        assert!(head.id == 21 && head.centre.distance(DVec2::new(1.25, 2.25)) < 1e-6 && (head.radius - 0.25).abs() < 1e-6);
    }

    #[test]
    fn the_symbols_of_a_file_keep_their_pens() {
        let (mut doc, view, heads) = plan(PlanKind::StructuralUp);
        doc.set_plan_tags(|p| {
            p.presentation = serde_json::json!({ "pens": [[0, [1, 1, 1], 0.1], [4, [2, 2, 2], 0.35], [16, [3, 3, 3], 0.5]], "line_groups": [[0, 4], [2, 14], [40, 3, "part"]] });
            (vec![], vec![])
        });
        project(&mut doc, &heads, &[[[8.0, 8.0], [9.0, 9.0]]]);
        let p = doc.plan(&view).unwrap();
        assert_eq!(p.symbol_pens, [(12, [2, 2, 2], 0.35), (26, [3, 3, 3], 0.5)]);
        assert_eq!(p.presentation["pens"], serde_json::json!([[0, [1, 1, 1], 0.1], [4, [3, 3, 3], 0.5]]));
        // the lines grouped by hand are the same ones as before
        assert_eq!(p.presentation["line_groups"], serde_json::json!([[0, 4], [2, 2]]));
        // what the plan draws besides stands after them
        assert_eq!((p.symbols.len(), p.symbols[38]), (39, [[8.0, 8.0], [9.0, 9.0]]));
    }
}
