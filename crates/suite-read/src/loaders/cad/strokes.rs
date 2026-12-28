//! How the lines of a drawing are drawn: the dashes and gaps of their line type and their width on
//! paper, of their own, of their layer or of the block they are in.

use super::{sheets, Builder, Item, Placement};
use acadrust::entities::{EntityCommon, LwPolyline};
use acadrust::types::LineWeight;
use acadrust::{CadDocument, EntityType};
use glam::{DMat4, DVec3};
use opencaddocument::acadrust;
use std::rc::Rc;

/// How many dashes one line is drawn in at most: one with more is grey to the eye, and is drawn
/// whole.
const MAX_DASHES: f64 = 2_000.0;
/// How many dashes the lines of a drawing are drawn in together in the model.
const MAX_TOTAL: usize = 1_000_000;
/// How long a dot is, to the length of its pattern.
const DOT: f64 = 0.01;

/// The lengths of a line type in its own units: a dash above 0, a gap below, a dot 0.
pub(super) type Pattern = Rc<Vec<f64>>;

/// The line type and the width a line is drawn with.
#[derive(Clone)]
pub(super) struct Stroke {
    /// Its line type with the name of that; none for a whole line.
    pub kind: Option<(Rc<str>, Pattern)>,
    /// Units of the drawing to a unit of the line type.
    pub scale: f64,
    /// Its width on paper (mm), when it is given one.
    pub width: Option<f64>,
}

impl Stroke {
    /// The whole line of nothing in particular, as one in no block takes from its block.
    pub(super) const PLAIN: Self = Self { kind: None, scale: 1.0, width: None };

    /// The stroke of an entity on `layer` in the block `parent` places.
    pub(super) fn of(document: &CadDocument, common: &EntityCommon, layer: Option<&acadrust::tables::Layer>, parent: &Stroke) -> Self {
        let of_layer = || layer.map_or("", |layer| layer.line_type.as_str());
        let kind = match common.linetype.as_str() {
            name if name.eq_ignore_ascii_case("ByBlock") => parent.kind.clone(),
            name if name.is_empty() || name.eq_ignore_ascii_case("ByLayer") => named(document, of_layer()),
            name => named(document, name),
        };
        let own = |weight: LineWeight| weight.millimeters().filter(|mm| *mm >= 0.0);
        let width = match common.line_weight {
            LineWeight::ByBlock => parent.width,
            LineWeight::ByLayer => layer.and_then(|layer| own(layer.line_weight)),
            // (the usual width is a setting of the program, not of the drawing)
            weight => own(weight),
        };
        let sound = |v: f64| if v.is_finite() && v > 0.0 { v } else { 1.0 };
        Self { kind, scale: sound(document.header.linetype_scale) * sound(common.linetype_scale), width }
    }

    /// The lengths of its line type in units of the drawing; none for a whole line.
    pub(super) fn lengths(&self) -> Vec<f64> {
        self.kind.iter().flat_map(|(_, pattern)| pattern.iter().map(|length| length * self.scale)).collect()
    }
}

/// The line type of a name, when it has gaps.
fn named(document: &CadDocument, name: &str) -> Option<(Rc<str>, Pattern)> {
    let kind = document.line_types.get(name)?;
    let lengths: Vec<f64> = kind.elements.iter().map(|element| element.length).collect();
    (lengths.iter().all(|l| l.is_finite()) && lengths.iter().any(|l| *l < 0.0)).then(|| (kind.name.as_str().into(), Rc::new(lengths)))
}

/// Where a line of `length` is drawn when its pattern is `lengths`: from and to along it. It
/// begins and ends with the first dash, what does not go into whole patterns shared by its two
/// ends. None for one that is drawn whole: one shorter than its pattern, or far too long for it.
fn drawn(length: f64, lengths: &[f64]) -> Option<Vec<[f64; 2]>> {
    let period: f64 = lengths.iter().map(|l| l.abs()).sum();
    if !(period > 0.0 && length.is_finite() && length >= period) { return None; }
    let first = lengths[0].max(0.0);
    let times = ((length - first) / period + 1e-9).floor();
    if times < 1.0 || times * lengths.len() as f64 > MAX_DASHES { return None; }
    // (a line of dots has no dash to make longer: its gaps are)
    let (spare, stretch) = if first > 0.0 { ((length - first - times * period).max(0.0) / 2.0, 1.0) } else { (0.0, length / (times * period)) };
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut at = spare;
    let repeated = (0..times as usize).flat_map(|_| lengths.iter()).chain(lengths[..1].iter().filter(|l| **l >= 0.0));
    let hair = DOT * period / 2.0;
    for l in repeated {
        let to = at + l.abs() * stretch;
        if *l > 0.0 {
            match out.last_mut() { Some(before) if before[1] >= at => before[1] = to, _ => out.push([at, to]) }
        } else if *l == 0.0 {
            out.push([(at - hair).max(0.0), (at + hair).min(length)]);
        }
        at = to;
    }
    if first > 0.0 {
        if let Some(begin) = out.first_mut() { begin[0] = 0.0; }
        if let Some(end) = out.last_mut() { end[1] = length; }
    }
    Some(out)
}

/// The lines along `points` drawn in a pattern; none when they are drawn whole.
pub(super) fn dashed(points: &[DVec3], lengths: &[f64]) -> Option<Vec<[DVec3; 2]>> {
    let length: f64 = points.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    let parts = drawn(length, lengths)?;
    let mut out = Vec::new();
    let mut parts = parts.into_iter().peekable();
    let mut from = 0.0;
    for pair in points.windows(2) {
        let run = pair[0].distance(pair[1]);
        if !(run > 0.0) { continue; }
        let to = from + run;
        while let Some(part) = parts.peek() {
            let (a, b) = (part[0].max(from), part[1].min(to));
            if b > a { out.push([a, b].map(|at| pair[0].lerp(pair[1], (at - from) / run))); }
            // one that goes on round the corner is taken up by the next piece
            if part[1] > to { break; }
            parts.next();
        }
        from = to;
    }
    Some(out)
}

/// The points of an entity made of lines, in the runs its pattern begins anew on: each side of a
/// polyline by itself, unless it is set to run on round its corners.
fn runs(entity: &EntityType, transform: &DMat4) -> Option<Vec<Vec<DVec3>>> {
    let chained = |lines: Vec<[DVec3; 2]>| -> Vec<DVec3> {
        let last = lines.last().map(|line| line[1]);
        lines.iter().map(|line| line[0]).chain(last).collect()
    };
    let sides = |polyline: LwPolyline| -> Vec<Vec<DVec3>> {
        let count = polyline.vertices.len();
        (0..if polyline.is_closed { count } else { count.saturating_sub(1) }).filter_map(|k| {
            let mut side = polyline.clone();
            (side.is_closed, side.vertices) = (false, vec![polyline.vertices[k], polyline.vertices[(k + 1) % count]]);
            crate::underlay::curves(&EntityType::LwPolyline(side), transform).map(chained)
        }).collect()
    };
    match entity {
        EntityType::LwPolyline(p) if !p.plinegen => {
            let mut plain = LwPolyline::new();
            (plain.is_closed, plain.elevation, plain.normal, plain.vertices) = (p.is_closed, p.elevation, p.normal, p.vertices.clone());
            Some(sides(plain))
        }
        // (one that is fitted to a curve has no corners)
        EntityType::Polyline2D(p) if p.flags.bits() & (128 | 2 | 4) == 0 => {
            let mut plain = LwPolyline::new();
            for v in &p.vertices { plain.add_point_with_bulge(acadrust::Vector2::new(v.location.x, v.location.y), v.bulge); }
            (plain.is_closed, plain.elevation, plain.normal) = (p.is_closed(), p.elevation, p.normal);
            Some(sides(plain))
        }
        _ => crate::underlay::curves(entity, transform).map(|lines| vec![chained(lines)]),
    }
}

impl Builder<'_> {
    /// The lines of an entity made of them, in its line type; false for any other entity.
    pub(super) fn stroked(&mut self, entity: &EntityType, transform: &DMat4, item: &Item) -> Result<bool, String> {
        let lengths = item.stroke.lengths();
        if lengths.is_empty() {
            let Some(lines) = crate::underlay::curves(entity, transform) else { return Ok(false) };
            self.lines(lines, item)?;
            return Ok(true);
        }
        let Some(runs) = runs(entity, transform) else { return Ok(false) };
        let mut lines = Vec::new();
        for points in runs {
            if !self.paper {
                match dashed(&points, &lengths) {
                    Some(dashes) if self.dashes + dashes.len() <= MAX_TOTAL => {
                        self.dashes += dashes.len();
                        lines.extend(dashes);
                    }
                    parts => {
                        if parts.is_some() { self.omit("line type of a line past the limit (drawn whole)"); }
                        lines.extend(points.windows(2).map(|pair| [pair[0], pair[1]]));
                    }
                }
            }
            if let Some(flat) = self.flat.as_mut().filter(|_| !item.hidden) {
                let layer = flat.layer(item.layer);
                flat.runs.push(sheets::FlatRun { points, lengths: lengths.clone(), color: item.color, layer, width: item.stroke.width });
            }
        }
        if !self.paper { self.modelled(lines, item)?; }
        Ok(true)
    }

    /// What an entity in the block at `parent` is placed with, on `layer`.
    pub(super) fn beneath(&self, transform: DMat4, item: &Item) -> Placement {
        Placement { transform, layer: Some(item.layer.to_owned()), color: item.color, hidden: item.hidden, stroke: item.stroke.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_begins_and_ends_with_a_dash_and_is_whole_when_it_is_short() {
        // a dash of 5 and a gap of 3: in 24 go two patterns and a dash, 3 left for the two ends
        let near = |got: Option<Vec<[f64; 2]>>, wanted: &[[f64; 2]]| {
            let got = got.unwrap();
            assert_eq!(got.len(), wanted.len(), "{got:?}");
            for (a, b) in got.iter().flatten().zip(wanted.iter().flatten()) { assert!((a - b).abs() < 1e-9, "{got:?}"); }
        };
        near(drawn(24.0, &[5.0, -3.0]), &[[0.0, 6.5], [9.5, 14.5], [17.5, 24.0]]);
        near(drawn(13.0, &[5.0, -3.0]), &[[0.0, 5.0], [8.0, 13.0]]);
        assert!(drawn(7.0, &[5.0, -3.0]).is_none() && drawn(12.9, &[5.0, -3.0]).is_none());
        assert!(drawn(1e6, &[5.0, -3.0]).is_none() && drawn(f64::NAN, &[5.0, -3.0]).is_none() && drawn(10.0, &[]).is_none());
        // dash, gap, dot, gap; and dots alone, that reach both ends
        near(drawn(22.0, &[5.0, -2.0, 0.0, -2.0]), &[[0.0, 9.0], [10.955, 11.045], [13.0, 22.0]]);
        near(drawn(9.0, &[0.0, -2.0]), &[[0.0, 0.01], [2.24, 2.26], [4.49, 4.51], [6.74, 6.76], [8.99, 9.0]]);
    }

    #[test]
    fn a_pattern_runs_on_round_a_corner() {
        let corner = [DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0), DVec3::new(10.0, 3.0, 0.0)];
        let lines = dashed(&corner, &[5.0, -3.0]).unwrap();
        assert_eq!(lines, [[DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)], [DVec3::new(8.0, 0.0, 0.0), corner[1]], [corner[1], corner[2]]]);
    }
}
