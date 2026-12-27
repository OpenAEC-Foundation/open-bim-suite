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
        if !raw.contains("IfcPile") {
            continue;
        }
        let props = model.element_props(id);
        let field = |key: &str| {
            props
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        if !props.iter().any(|(_, v)| v == "IfcPile") {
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
        if !plan.kind.looks_up() || plan.marks_piles() || plan.presentation.get("origin").is_none() {
            return;
        }
        let Some(symbols) = recover(plan, heads) else {
            return;
        };
        plan.presentation["pileGraphics"] = serde_json::json!(&symbols);
        symbols
    };
    for symbol in symbols {
        let Some(head) = heads.get(&symbol.owner) else {
            continue;
        };
        if plan
            .hidden
            .contains(&crate::units::UnitKey::Element(model.element_key(head.id)))
        {
            continue;
        }
        let c = head.centre;
        let r = head.radius;
        let start = lines.len();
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
        plan.symbol_hits.push(SymbolHit {
            element: head.id,
            centre: c.to_array(),
            radius: r,
            lines: start..lines.len(),
        });
        let mut note = Note {
            at: (c + DVec2::from(symbol.offset)).to_array(),
            text: symbol.label,
            size: symbol.size,
            align: Align::Left,
            angle: 0.,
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
