//! The dimensions the rules of a drawing set give a floor plan: across a wall, along it, over its
//! openings, and from an element to the nearest grids. And what they give a section: how thick
//! its floors are, how high its walls stand and the openings in them, how far an element is from the
//! grid lines, and level marks beside it.
//!
//! Every point holds on to its element or its grid line, as a point clicked by hand does, so the
//! dimension follows them. Applied again, a dimension is made anew where its element changed, one
//! the user changed stays as it is, and one the user took off does not come back.

use crate::app::App;
use crate::document::Anchor;
use crate::labels::described;
use bim_core::element::PlanarForm;
use bim_core::datum::GridDef;
use bim_core::{PlanarDef, Shape};
use bim_library::annotate::{DrawingSet, Gives, Measure};
use glam::DVec2;
use std::collections::BTreeMap;

/// How far the line of the first dimension beside an element stands from it, and how much further
/// each next one (metres on paper).
const FIRST: f64 = 0.006;
const NEXT: f64 = 0.008;
/// Two points nearer than this are one (metres).
const SAME: f64 = 0.001;

/// A point of a dimension with what it holds on to.
type Held = ([f64; 2], Option<Anchor>);

/// Whether two directions run alike, either way.
fn alike(a: DVec2, b: DVec2) -> bool {
    a.perp_dot(b).abs() < 1e-3
}

/// The two ends of an element that runs level, with its direction.
fn run(shape: &Shape) -> Option<(DVec2, DVec2, DVec2)> {
    let (a, b) = match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => (*start, *end),
        Shape::Linear(l) => (l.start.truncate(), l.end.truncate()),
        Shape::System(s) => (s.start, s.end),
        _ => return None,
    };
    Some((a, b, (b - a).try_normalize().filter(|_| a.distance(b) > SAME)?))
}

/// The point `along` element `id` from its start and `left` of its line.
fn on(id: u64, a: DVec2, u: DVec2, along: f64, left: f64, side: i8) -> Held {
    ((a + u * along + u.perp() * left).to_array(), Some(Anchor { element: id, point: 0, offset: [along, left], lost: false, side, grid: false }))
}

/// Across a wall: from face to face, over its layers with `layers`, where no opening is.
fn across(id: u64, shape: &Shape, layers: bool) -> Option<Vec<Held>> {
    let Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) = shape else { return None };
    let (a, b, u) = run(shape)?;
    let (long, total) = (a.distance(b), p.total_thickness());
    // the middle of the longest stretch without an opening
    let mut openings: Vec<(f64, f64)> = p.openings.iter().map(|o| (o.along, o.along + o.width)).collect();
    openings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut from, mut best) = (0.0_f64, (0.0, 0.0));
    for (lo, hi) in openings.into_iter().chain([(long, long)]) {
        if lo - from > best.1 - best.0 {
            best = (from, lo);
        }
        from = from.max(hi);
    }
    let along = if best.1 > best.0 { (best.0 + best.1) / 2.0 } else { long / 2.0 };
    // the layers run from the exterior face, on the right of the wall, inwards
    let mut points = vec![on(id, a, u, along, -total / 2.0, -1)];
    if let Some(b) = p.build_up.as_ref().filter(|b| layers && b.layers.len() > 1) {
        let mut at = -total / 2.0;
        for layer in &b.layers[..b.layers.len() - 1] {
            at += layer.thickness;
            points.push(on(id, a, u, along, at, 0));
        }
    }
    points.push(on(id, a, u, along, total / 2.0, 1));
    Some(points)
}

/// Over the openings of a wall: one line from end to end with `chain`, else each its width.
fn over_openings(id: u64, shape: &Shape, chain: bool) -> Vec<Vec<Held>> {
    let (Shape::Planar(p), Some((a, b, u))) = (shape, run(shape)) else { return Vec::new() };
    let mut openings: Vec<(f64, f64)> = p.openings.iter().map(|o| (o.along, o.along + o.width)).collect();
    openings.sort_by(|a, b| a.0.total_cmp(&b.0));
    if openings.is_empty() {
        return Vec::new();
    }
    if !chain {
        return openings.into_iter().map(|(lo, hi)| vec![on(id, a, u, lo, 0.0, 0), on(id, a, u, hi, 0.0, 0)]).collect();
    }
    let mut at: Vec<f64> = [0.0, a.distance(b)].into_iter().chain(openings.into_iter().flat_map(|(lo, hi)| [lo, hi])).collect();
    at.sort_by(f64::total_cmp);
    vec![at.into_iter().map(|t| on(id, a, u, t, 0.0, 0)).collect()]
}

/// From the middle of an element square to the grid lines beside it: with `chain` from the one on
/// this side over the element to the one on the other, else to the nearest. An element that stands
/// on a grid line gets nothing across it.
fn to_grids(id: u64, shape: &Shape, grids: &[GridDef], chain: bool) -> Vec<Vec<Held>> {
    let level = run(shape);
    let (at, held) = match (&level, shape) {
        (Some((a, b, u)), _) => ((*a + *b) / 2.0, on(id, *a, *u, a.distance(*b) / 2.0, 0.0, 0)),
        (None, Shape::Linear(l)) => (l.start.truncate(), (l.start.truncate().to_array(), Some(Anchor { element: id, point: 0, offset: [0.0; 2], lost: false, side: 0, grid: false }))),
        (None, Shape::Point(p)) => (p.at.truncate(), (p.at.truncate().to_array(), Some(Anchor { element: id, point: 0, offset: [0.0; 2], lost: false, side: 0, grid: false }))),
        _ => return Vec::new(),
    };
    let straight: Vec<(usize, &GridDef, DVec2)> = grids.iter().enumerate().filter_map(|(k, g)| Some((k, g, (g.end - g.start).try_normalize()?))).collect();
    // the ways the lines run that are asked for: along an element that has a direction, else all
    let mut ways: Vec<DVec2> = Vec::new();
    for (_, _, u) in &straight {
        if level.as_ref().is_none_or(|(_, _, along)| alike(*along, *u)) && !ways.iter().any(|w| alike(*w, *u)) {
            ways.push(*u);
        }
    }
    let mut out = Vec::new();
    for way in ways {
        let across = way.perp();
        // each line of this way: how far it lies across, and the foot of the element on it
        let mut beside: Vec<(f64, Held)> = straight
            .iter()
            .filter(|(_, _, u)| alike(*u, way))
            .map(|(k, g, u)| {
                let along = (at - g.start).dot(*u);
                let foot = g.start + *u * along;
                ((foot - at).dot(across), (foot.to_array(), Some(Anchor { element: *k as u64, point: 0, offset: [along, 0.0], lost: false, side: 0, grid: true })))
            })
            .collect();
        if beside.iter().any(|(d, _)| d.abs() < SAME) {
            continue;
        }
        beside.sort_by(|a, b| a.0.total_cmp(&b.0));
        let before = beside.iter().rev().find(|(d, _)| *d < 0.0);
        let after = beside.iter().find(|(d, _)| *d > 0.0);
        let points: Vec<Held> = match (before, after) {
            (Some(b), Some(a)) if chain => vec![b.1, held, a.1],
            (Some(b), Some(a)) if b.0.abs() <= a.0 => vec![b.1, held],
            (_, Some(a)) => vec![held, a.1],
            (Some(b), None) => vec![b.1, held],
            (None, None) => continue,
        };
        out.push(points);
    }
    out
}

/// Where the openings of a wall are seen in the upright section `plane` that looks `ahead`, each
/// height once: (how far along the section, the sill, the head). A wall that runs across the
/// section shows the opening the section goes through.
fn openings_seen(shape: &Shape, plane: crate::dim_refs::Plane, from: DVec2, ahead: DVec2) -> Vec<(f64, f64, f64)> {
    let (Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, .. }, openings, .. }), Some((a, _, u))) = (shape, run(shape)) else { return Vec::new() };
    let station = |t: f64| plane.project((a + u * t).extend(0.0)).x;
    let into = u.dot(ahead);
    let mut seen: Vec<(f64, f64, f64)> = Vec::new();
    for o in openings {
        let middle = o.along + o.width / 2.0;
        let t = if into.abs() < 0.5 { middle } else { (from - a).dot(ahead) / into };
        let (sill, head) = (base + o.sill, base + o.sill + o.height);
        if (o.along..=o.along + o.width).contains(&t) && !seen.iter().any(|(_, s, h)| (s - sill).abs() < SAME && (h - head).abs() < SAME) {
            seen.push((station(t), sill, head));
        }
    }
    seen
}

#[easy_ext::ext(RuleDimensionsExt)]
pub impl App {
    /// Gives floor plan `view` the dimensions the rules of `set` ask for: (how many were added,
    /// how many no rule asks for any more were taken off).
    fn apply_dimension_rules(&mut self, view: &str, set: &DrawingSet) -> (usize, usize) {
        let Some(level) = self.document.plan(view).map(|p| p.level.clone()) else { return (0, 0) };
        let rules: Vec<(&str, &bim_library::annotate::Filter, Measure, bool)> = set
            .rules
            .iter()
            .filter(|r| !r.off)
            .filter_map(|r| match r.gives {
                Gives::Dimension { measure, chain } => Some((r.key.as_str(), &r.filter, measure, chain)),
                Gives::Label { .. } | Gives::Level => None,
            })
            .collect();
        let lang = crate::app::kinds::library::explorer_tab::lang(crate::app::generated_language());
        let grid = self.modeller.model.grid;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        let mut shapes: Vec<(u64, Shape, bim_library::annotate::Described)> = Vec::new();
        if !rules.is_empty() {
            for e in self.modeller.model.iter().filter(|e| e.level.as_deref().is_none_or(|l| l == level)) {
                shapes.push((e.id.0, e.shape_in_project(&grid), described(e, &grid, &levels, &self.library, lang)));
            }
        }
        // a line beside an element stands on its side away from the middle of the plan
        let middles: Vec<DVec2> = shapes.iter().filter_map(|(_, s, _)| run(s)).map(|(a, b, _)| (a + b) / 2.0).collect();
        let centre = middles.iter().sum::<DVec2>() / middles.len().max(1) as f64;
        let outward = |mut points: Vec<Held>| {
            let (a, b) = (DVec2::from(points[0].0), DVec2::from(points[points.len() - 1].0));
            if ((a + b) / 2.0 - centre).dot((b - a).perp()) < -1e-9 {
                points.reverse();
            }
            points
        };
        let mut lines: BTreeMap<u64, usize> = BTreeMap::new();
        let mut wanted: Vec<(String, u64, usize)> = Vec::new();
        let mut added = 0;
        for (rule, filter, measure, chain) in rules {
            let taken: Vec<&(u64, Shape, _)> = shapes.iter().filter(|(_, _, d)| filter.takes(d)).collect();
            // (the element it is of, its points, whether its line stands beside the element)
            let mut made: Vec<(u64, Vec<Held>, bool)> = Vec::new();
            match measure {
                Measure::Thickness => made.extend(taken.iter().filter_map(|(id, shape, _)| Some((*id, across(*id, shape, chain)?, false)))),
                Measure::Openings => made.extend(taken.iter().flat_map(|(id, shape, _)| over_openings(*id, shape, chain).into_iter().map(move |p| (*id, p, true)))),
                Measure::Grids => made.extend(taken.iter().flat_map(|(id, shape, _)| to_grids(*id, shape, self.modeller.model.grids(), chain).into_iter().map(move |p| (*id, p, false)))),
                Measure::Length => {
                    let ends = |id: u64, a: DVec2, b: DVec2, u: DVec2| [on(id, a, u, 0.0, 0.0, 0), on(id, a, u, a.distance(b), 0.0, 0)];
                    // what lies in one line, for a chain: its direction, how far off the origin
                    let mut in_line: Vec<(DVec2, f64, u64, Vec<Held>)> = Vec::new();
                    for (id, shape, _) in &taken {
                        let Some((a, b, u)) = run(shape) else { continue };
                        let off = a.perp_dot(u);
                        let same = in_line.iter_mut().find(|(w, o, ..)| chain && alike(*w, u) && (a.perp_dot(*w) - o).abs() < SAME && (b.perp_dot(*w) - o).abs() < SAME);
                        match same {
                            Some((.., points)) => points.extend(ends(*id, a, b, u)),
                            None => in_line.push((u, off, *id, ends(*id, a, b, u).to_vec())),
                        }
                    }
                    for (u, _, id, mut points) in in_line {
                        let station = |p: &Held| DVec2::from(p.0).dot(u);
                        points.sort_by(|a, b| station(a).total_cmp(&station(b)));
                        points.dedup_by(|a, b| (station(a) - station(b)).abs() < SAME);
                        made.push((id, points, true));
                    }
                }
            }
            let mut places: BTreeMap<u64, usize> = BTreeMap::new();
            for (id, points, beside) in made {
                let place = places.entry(id).or_default();
                let mut offset = FIRST;
                if beside {
                    // the openings a wall has each on their own stand in one line
                    let line = lines.entry(id).or_default();
                    if *place == 0 {
                        *line += 1;
                    }
                    offset += NEXT * (*line - 1) as f64;
                }
                let points = if beside { outward(points) } else { points };
                added += usize::from(self.document.place_rule_dimension(view, (rule, id, *place), &points, offset));
                wanted.push((rule.to_string(), id, *place));
                *place += 1;
            }
        }
        (added, self.document.keep_rule_dimensions(view, &wanted))
    }

    /// Gives section or elevation `view` the dimensions and the level marks the rules of `set` ask
    /// for: (how many were added, how many no rule asks for any more were taken off).
    fn apply_section_rules(&mut self, view: &str, set: &DrawingSet) -> (usize, usize) {
        use crate::dim_refs::DimRefsExt;
        let Some(section) = self.document.section(view).filter(|s| s.is_upright()) else { return (0, 0) };
        let Some(plane) = self.dimension_plane(view) else { return (0, 0) };
        let (scale, crop) = (section.scale, section.crop);
        let (along, ahead) = section.axes();
        let (from, along, ahead) = (DVec2::from(section.from), DVec2::from(along), DVec2::from(ahead));
        let long = from.distance(DVec2::from(section.to));
        let deep = section.depth;
        let lang = crate::app::kinds::library::explorer_tab::lang(crate::app::generated_language());
        let grid = self.modeller.model.grid;
        let levels: Vec<(String, String)> = self.document.levels().iter().map(|l| (l.path.clone(), l.name.clone())).collect();
        // what the section shows: each element with its box in the drawing, and whether it is cut
        let mut shown = Vec::new();
        for e in self.modeller.model.iter() {
            let shape = e.shape_in_project(&grid);
            let Some((lo, hi)) = crate::dim_refs::bounds3(&shape) else { continue };
            let corners = [DVec2::new(lo.x, lo.y), DVec2::new(hi.x, lo.y), DVec2::new(lo.x, hi.y), DVec2::new(hi.x, hi.y)].map(|c| c - from);
            let range = |way: DVec2| corners.iter().fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(c.dot(way)), b.max(c.dot(way))));
            let ((left, right), (near, far)) = (range(along), range(ahead));
            let inside = right > SAME && left < long - SAME && far > -SAME && near < deep;
            let in_crop = crop.is_none_or(|(a, b)| right > a[0] && left < b[0] && hi.z > a[1] && lo.z < b[1]);
            if inside && in_crop {
                let (a, b) = crop.map_or((0.0, long), |(a, b)| (a[0].max(0.0), b[0].min(long)));
                shown.push((e.id.0, described(e, &grid, &levels, &self.library, lang), shape, left.max(a), right.min(b), hi.z, near <= SAME));
            }
        }
        let edges = shown.iter().fold((f64::MAX, f64::MIN), |(a, b), s| (a.min(s.3), b.max(s.4)));
        let (mut marks, mut dims): (Vec<(String, u64, usize)>, Vec<(String, u64, usize)>) = (Vec::new(), Vec::new());
        let (mut added, mut columns) = (0, 0);
        // the grid lines that stand in it: which, and where
        let mut lines: Vec<(usize, f64)> = self.modeller.model.grids().iter().enumerate().filter_map(|(k, g)| Some((k, self.grid_across(plane, g)?))).collect();
        lines.sort_by(|a, b| a.1.total_cmp(&b.1));
        let hold = |shape: &Shape, id: u64, u: f64, z: f64| crate::dim_refs::hold_height(plane, id, shape, u, z);
        for rule in set.rules.iter().filter(|r| !r.off) {
            let taken: Vec<_> = shown.iter().filter(|s| rule.filter.takes(&s.1)).collect();
            match rule.gives {
                Gives::Level => {
                    // one mark for each height, beside what is drawn
                    let mut heights: Vec<f64> = Vec::new();
                    for (id, .., top, _) in taken {
                        if heights.iter().any(|h| (h - top).abs() < SAME) || crop.is_some_and(|(a, b)| *top < a[1] || *top > b[1]) {
                            continue;
                        }
                        heights.push(*top);
                        added += usize::from(self.document.place_rule_level(view, (&rule.key, *id, 0), [edges.1 + FIRST * scale, *top]));
                        marks.push((rule.key.clone(), *id, 0));
                    }
                }
                Gives::Dimension { measure: Measure::Thickness, chain } => {
                    for (id, _, shape, left, right, ..) in taken.into_iter().filter(|s| s.6) {
                        let Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) = shape else { continue };
                        // (off the middle, where a label stands)
                        let u = left + (right - left) / 3.0;
                        let bottom = top - p.total_thickness();
                        let mut heights = vec![bottom];
                        if let Some(b) = p.build_up.as_ref().filter(|b| chain && b.layers.len() > 1) {
                            // the layers of a floor run from its top down
                            let mut at = *top;
                            let inner: Vec<f64> = b.layers[..b.layers.len() - 1].iter().map(|layer| { at -= layer.thickness; at }).collect();
                            heights.extend(inner.into_iter().rev());
                        }
                        heights.push(*top);
                        let points: Vec<Held> = heights.into_iter().map(|z| hold(shape, *id, u, z)).collect();
                        added += usize::from(self.document.place_rule_dimension(view, (&rule.key, *id, 0), &points, 0.0));
                        dims.push((rule.key.clone(), *id, 0));
                    }
                }
                Gives::Dimension { measure: Measure::Length, chain } => {
                    // how high the walls stand, beside what is drawn; walls alike give one
                    let mut runs: Vec<(u64, Vec<Held>)> = Vec::new();
                    for (id, _, shape, ..) in taken {
                        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) = shape else { continue };
                        let same = |points: &Vec<Held>| points.iter().any(|p| (p.0[1] - base).abs() < SAME) && points.iter().any(|p| (p.0[1] - base - height).abs() < SAME);
                        if runs.iter().any(|(_, points)| same(points)) {
                            continue;
                        }
                        let ends = [hold(shape, *id, edges.0, *base), hold(shape, *id, edges.0, base + height)];
                        match runs.first_mut().filter(|_| chain) {
                            Some((_, points)) => points.extend(ends),
                            None => runs.push((*id, ends.to_vec())),
                        }
                    }
                    for (id, mut points) in runs {
                        points.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
                        points.dedup_by(|a, b| (a.0[1] - b.0[1]).abs() < SAME);
                        added += usize::from(self.document.place_rule_dimension(view, (&rule.key, id, 0), &points, FIRST + NEXT * columns as f64));
                        dims.push((rule.key.clone(), id, 0));
                        columns += 1;
                    }
                }
                Gives::Dimension { measure: Measure::Openings, chain } => {
                    // from sill to head, over the whole wall with a chain
                    for (id, _, shape, left, right, ..) in taken {
                        let Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) = shape else { continue };
                        let seen = openings_seen(shape, plane, from, ahead).into_iter().filter(|(u, ..)| (*left..=*right).contains(u));
                        for (place, (u, sill, head)) in seen.enumerate() {
                            let mut heights = if chain { vec![*base, sill, head, base + height] } else { vec![sill, head] };
                            heights.sort_by(f64::total_cmp);
                            heights.dedup_by(|a, b| (*a - *b).abs() < SAME);
                            let points: Vec<Held> = heights.into_iter().map(|z| hold(shape, *id, u, z)).collect();
                            added += usize::from(self.document.place_rule_dimension(view, (&rule.key, *id, place), &points, 0.0));
                            dims.push((rule.key.clone(), *id, place));
                        }
                    }
                }
                Gives::Dimension { measure: Measure::Grids, chain } => {
                    // under the element, to the grid lines beside it; elements over each other give one
                    let mut done: Vec<f64> = Vec::new();
                    for (id, _, shape, ..) in taken {
                        let flat = matches!(shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }));
                        // (what runs along the section has no place of its own between the lines)
                        if flat || run(shape).is_some_and(|(_, _, way)| way.dot(along).abs() > 0.5) {
                            continue;
                        }
                        let Some((lo, hi)) = crate::dim_refs::box_in(shape, plane) else { continue };
                        let u = (lo.x + hi.x) / 2.0;
                        if lines.iter().any(|(_, at)| (at - u).abs() < SAME) || done.iter().any(|at| (at - u).abs() < SAME) {
                            continue;
                        }
                        let foot = |(k, at): (usize, f64)| -> Held { ([at, lo.y], Some(Anchor { element: k as u64, point: 0, offset: [0.0, lo.y], lost: false, side: 0, grid: true })) };
                        let before = lines.iter().rev().find(|(_, at)| *at < u).copied();
                        let after = lines.iter().find(|(_, at)| *at > u).copied();
                        let own = hold(shape, *id, u, lo.y);
                        let mut points = match (before, after) {
                            (Some(b), Some(a)) if chain => vec![foot(b), own, foot(a)],
                            (Some(b), Some(a)) if u - b.1 <= a.1 - u => vec![foot(b), own],
                            (_, Some(a)) => vec![own, foot(a)],
                            (Some(b), None) => vec![foot(b), own],
                            (None, None) => continue,
                        };
                        // (the other way round its line stands under it)
                        points.reverse();
                        done.push(u);
                        added += usize::from(self.document.place_rule_dimension(view, (&rule.key, *id, 0), &points, FIRST));
                        dims.push((rule.key.clone(), *id, 0));
                    }
                }
                Gives::Label { .. } => {}
            }
        }
        (added, self.document.keep_rule_dimensions(view, &dims) + self.document.keep_rule_levels(view, &marks))
    }
}
