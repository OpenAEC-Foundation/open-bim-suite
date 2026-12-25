//! The model's grid lines and levels in the viewport, and picking a grid. The 3D view shows the
//! grids where they are; a floor plan just above its cut, so the floor it looks at does not hide
//! them; a section or elevation the grids it crosses, upright, and the levels across it, just in
//! front of its cut. A click on a grid's line or on one of its bubbles picks it, unless something
//! lies in front of the line there (the bubbles are drawn on top, so they are always seen). The
//! picked grid is drawn in the accent colour and the properties pane shows it; a click on
//! anything else, Escape, or switching the grid lines off lets it go.

use crate::app::{prop_row, App, Message};
use crate::annotations::{Datum, DatumKind};
use crate::document::SectionView;
use crate::model::GridLine;
use crate::theme::Palette;
use glam::Vec3;
use iced::widget::{button, column, container, text, text_input};
use iced::{Center, Element, Length, Point};
use openaec_ui::design::a11y;
use openaec_ui::Language;

/// How far in front of a view's cut its grid lines and levels are drawn (metres): over the cut
/// faces, never under them.
pub const IN_FRONT: f32 = 0.05;

/// Dimension rows run across the common span of parallel grid lines, inside
/// their heads. The overall row stays nearest the bubbles, with the chain
/// towards the building. Compress the offsets for very short grid lines.
fn dimension_rows(dir: glam::Vec2, lines: &[usize], grids: &[GridLine], extension:f32) -> Option<(f32, f32)> {
    let mut start = f32::NEG_INFINITY;
    let mut end = f32::INFINITY;
    for &i in lines {
        let grid = &grids[i];
        let a = glam::Vec2::new(grid.a[0], grid.a[1]).dot(dir);
        let b = glam::Vec2::new(grid.b[0], grid.b[1]).dot(dir);
        start = start.max(a.min(b) - extension);
        end = end.min(a.max(b) + extension);
    }
    let span = end - start;
    if span <= 0.001 {
        return None;
    }
    let total = start + 0.6_f32.min(span * 0.2);
    let chain = total + 1.0_f32.min(span * 0.3);
    Some((chain, total))
}

/// The distances between parallel grid lines in millimetres.
pub fn grid_dimensions(grids: &[GridLine]) -> Vec<crate::annotations::Measurement> {
    grid_rows(grids,crate::annotations::grid_extension())
}

/// Clip a finite extended segment in the local frame of the rotated box.
/// Keep the original datum index so selection still resolves to the model.
fn clip_grid(mut d: Datum, section:crate::section::SectionBox)->Option<Datum>{
    let line=crate::annotations::extended_line(&d.line);
    if line.is_curved() {
        let (z0,z1)=(f64::from(line.a[2]),f64::from(line.b[2]));
        let (from,to)=line.course().within(|t,p|section.contains(p.extend(z0+(z1-z0)*t).as_vec3()))?;
        d.line=line.part(from,to);
        d.clipped=Some([from>0.,to<1.]);
        return Some(d);
    }
    let (a,b)=(line.a,line.b);
    let (a,b)=(Vec3::from_array(a),Vec3::from_array(b));
    let p=section.to_local(a);
    let v=section.to_local(b)-p;
    let (mut lo,mut hi)=(0.0_f32,1.0_f32);
    for i in 0..3 {
        if v[i].abs()<1e-7 {
            if p[i]<section.min[i] || p[i]>section.max[i] {return None}
        }else{
            let u=(section.min[i]-p[i])/v[i];
            let w=(section.max[i]-p[i])/v[i];
            lo=lo.max(u.min(w));
            hi=hi.min(u.max(w));
            if lo>=hi {return None}
        }
    }
    d.line.a=a.lerp(b,lo).to_array();
    d.line.b=a.lerp(b,hi).to_array();
    d.clipped=Some([lo>0.,hi<1.]);
    Some(d)
}

/// The cosine from which two grid lines run the same way.
const PARALLEL: f32 = 0.99999;
/// The most two grid lines beside each other in a fan are turned from each other (degrees).
const FAN: f64 = 15.0;

/// How far along section `s` (which runs `along`) grid line `g` crosses its line, on or past the
/// ends of the section: a curved one may cross it twice.
pub fn grid_crossings(s: &SectionView, along: [f64; 2], g: &GridLine) -> Vec<f64> {
    use glam::DVec2;
    let (from, along) = (DVec2::from_array(s.from), DVec2::from_array(along));
    let course = g.course();
    if g.is_curved() {
        // (farther than the arc reaches on both sides)
        let reach = course.start.distance(from) + 2.0 * course.length();
        return course.crossings(&bim_core::Course::straight(from - along * reach, from + along * reach)).into_iter().map(|p| (p - from).dot(along)).collect();
    }
    let d = course.end - course.start;
    let det = along.perp_dot(d);
    if det.abs() < 1e-6 * d.length() {
        return Vec::new();
    }
    let w = course.start - from;
    let t = w.perp_dot(along) / det;
    // (a line that ends on the section still counts)
    if (-1e-3..=1.0 + 1e-3).contains(&t) { vec![w.perp_dot(d) / det] } else { Vec::new() }
}

/// How far off the ends of the grid lines their distances are written (metres on paper): inside,
/// as the bubbles stand outside, with the figures between the two.
pub const INSIDE_BUBBLES: f64 = -0.005;

/// A chain of distances between grid lines: its points, and how far off them its line runs
/// (metres on paper, to the left of the way it runs).
pub type GridRow = (Vec<[f64; 2]>, f64);

/// The distances between the parallel grid lines of a plan: a chain for each way they run, at the
/// ends they all reach, clear of the bubbles.
pub fn parallel_dimensions(grids: &[GridLine]) -> Vec<GridRow> {
    let mut groups: Vec<(glam::DVec2, Vec<&GridLine>)> = Vec::new();
    for g in grids.iter().filter(|g| !g.is_curved()) {
        let way = g.course().way(0.0);
        if way == glam::DVec2::ZERO {
            continue;
        }
        match groups.iter_mut().find(|(w, _)| w.dot(way).abs() > f64::from(PARALLEL)) {
            Some(group) => group.1.push(g),
            None => groups.push((way, vec![g])),
        }
    }
    let mut rows = Vec::new();
    for (way, lines) in groups.into_iter().filter(|(_, lines)| lines.len() > 1) {
        // below for lines that run up the plan, on the left for those that run across it
        let out = if way.y.abs() > way.x.abs() { way * -way.y.signum() } else { way * -way.x.signum() };
        let at = lines.iter().map(|g| g.course()).map(|c| c.start.dot(out).max(c.end.dot(out))).fold(f64::INFINITY, f64::min);
        // the figures stand to the left of the way a chain runs
        let along = -out.perp();
        let mut across: Vec<f64> = lines.iter().map(|g| g.course().start.dot(along)).collect();
        across.sort_by(f64::total_cmp);
        across.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        if across.len() > 1 {
            rows.push((across.iter().map(|d| (out * at + along * *d).to_array()).collect(), INSIDE_BUBBLES));
        }
    }
    rows
}

/// How much nearer to a centre one part of a curved grid line may lie than another (metres) for it
/// to be a ring about that centre.
const CONCENTRIC: f64 = 0.02;

/// The distances between grid lines that are not parallel: of straight ones that fan out, from
/// each to the next at their wider ends; of curved ones about one centre, across them where
/// [`across_rings`] says. Each row runs so that its left side is outward.
pub fn fanned_dimensions(grids: &[GridLine]) -> Vec<GridRow> {
    use glam::DVec2;
    let mut rows = Vec::new();
    // the straight ones no other runs parallel to, turned to run one way and in order of their turn
    let straight: Vec<bim_core::Course> = grids.iter().filter(|g| !g.is_curved()).map(|g| g.course()).filter(|c| c.length() > 1e-6).collect();
    let alone: Vec<bim_core::Course> = straight.iter().filter(|c| straight.iter().filter(|o| o.way(0.0).dot(c.way(0.0)).abs() > f64::from(PARALLEL)).count() == 1).copied().collect();
    if let Some(first) = alone.first().map(|c| c.way(0.0)) {
        let mut turned: Vec<(f64, bim_core::Course)> = alone.iter().map(|c| {
            let c = if c.way(0.0).dot(first) < 0.0 { bim_core::Course::straight(c.end, c.start) } else { *c };
            (first.angle_to(c.way(0.0)).to_degrees(), c)
        }).collect();
        turned.sort_by(|a, b| a.0.total_cmp(&b.0));
        for fan in turned.chunk_by(|a, b| b.0 - a.0 <= FAN && a.1.crossings(&b.1).is_empty()).filter(|fan| fan.len() > 2) {
            let lines: Vec<bim_core::Course> = fan.iter().map(|(_, c)| *c).collect();
            let spread = |end: fn(&bim_core::Course) -> DVec2| lines.windows(2).map(|w| end(&w[0]).distance(end(&w[1]))).sum::<f64>();
            let at_end = spread(|c| c.end) >= spread(|c| c.start);
            // where the outer two would meet: when all point there, the row lies on one ring
            let far = |c: &bim_core::Course| bim_core::Course::straight(c.at(-1e3), c.at(1e3));
            let centre = far(&lines[0]).crossings(&far(&lines[lines.len() - 1])).first().copied()
                .filter(|m| lines.iter().all(|c| c.way(0.0).perp_dot(*m - c.start).abs() < 0.01));
            let mut points: Vec<DVec2> = lines.iter().map(|c| if at_end { c.end } else { c.start }).collect();
            if let Some(m) = centre {
                let ring = points.iter().map(|p| p.distance(m)).fold(f64::INFINITY, f64::min);
                points = points.iter().map(|p| m + (*p - m).normalize_or_zero() * ring).collect();
            }
            let outward = lines[lines.len() / 2].way(0.0) * if at_end { 1.0 } else { -1.0 };
            if (points[points.len() - 1] - points[0]).perp().dot(outward) < 0.0 {
                points.reverse();
            }
            // each distance is measured straight from line to line
            rows.extend(points.windows(2).map(|w| (vec![w[0].to_array(), w[1].to_array()], INSIDE_BUBBLES)));
        }
    }
    // the curved ones, by their centre: that of the one that turns furthest, as a flat arc drawn
    // to the centimetre has its own centre well beside it. One is about a centre when all of it
    // lies as far from it.
    let mut curved: Vec<(f64, DVec2, bim_core::Course)> = grids.iter().filter(|g| g.is_curved()).map(|g| g.course())
        .filter_map(|c| c.circle().map(|(centre, radius)| (c.length() / radius, centre, c))).collect();
    curved.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut rings: Vec<(DVec2, Vec<(f64, bim_core::Course)>)> = Vec::new();
    for (_, centre, c) in curved {
        let about = |o: DVec2| {
            let far = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| c.at(t).distance(o));
            let (lo, hi) = far.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), r| (lo.min(*r), hi.max(*r)));
            (hi - lo < CONCENTRIC).then_some((lo + hi) / 2.0)
        };
        match rings.iter_mut().find_map(|(o, ring)| about(*o).map(|r| (r, ring))) {
            Some((radius, ring)) => ring.push((radius, c)),
            None => rings.push((centre, vec![(centre.distance(c.at(0.5)), c)])),
        }
    }
    for (centre, mut ring) in rings.into_iter().filter(|(_, ring)| ring.len() > 1) {
        ring.sort_by(|a, b| a.0.total_cmp(&b.0));
        let widest = ring[ring.len() - 1].1;
        let (ray, at_ends) = across_rings(centre, &ring, &straight);
        let mut points: Vec<[f64; 2]> = ring.iter().map(|(r, _)| (centre + ray * *r).to_array()).collect();
        if ray.perp().dot(-widest.way(0.0)) < 0.0 {
            points.reverse();
        }
        rows.push((points, if at_ends { INSIDE_BUBBLES } else { crate::document::DIMENSION_OFFSET }));
    }
    rows
}

/// The way from `centre` along which the distances between the curved grid lines about it are
/// measured: along the line their first ends lie on, when that is one line; else through a part
/// all of them run through, between the first two straight ones that cross it there, clear of what
/// stands on those. When no way crosses all, along the first end of the widest. And whether it runs
/// along their ends, where the bubbles stand.
fn across_rings(centre: glam::DVec2, ring: &[(f64, bim_core::Course)], straight: &[bim_core::Course]) -> (glam::DVec2, bool) {
    let way = |p: glam::DVec2| (p - centre).normalize_or_zero();
    let first = way(ring[ring.len() - 1].1.start);
    // each from its first end on, as turns from the widest's, all the same way round
    let on = first.angle_to(way(ring[ring.len() - 1].1.at(0.5))).signum();
    let turn = |p: glam::DVec2| first.angle_to(way(p)) * on;
    let ends: Vec<(f64, f64)> = ring.iter().map(|(_, c)| (turn(c.start), turn(c.end))).map(|(a, b)| (a.min(b), a.max(b))).collect();
    let (from, to) = ends.iter().fold((f64::NEG_INFINITY, f64::INFINITY), |(from, to), (a, b)| (from.max(*a), to.min(*b)));
    if ends.iter().all(|(a, _)| a.abs() < 0.5f64.to_radians()) || from >= to {
        return (first, true);
    }
    let mut crossing: Vec<f64> = straight.iter().filter(|c| c.way(0.0).perp_dot(centre - c.start).abs() < 0.5).map(|c| turn(c.at(0.5))).filter(|t| (from..=to).contains(t)).collect();
    crossing.sort_by(f64::total_cmp);
    crossing.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let at = match crossing[..] {
        [a, b, ..] => (a + b) / 2.0,
        _ => (from + to) / 2.0,
    };
    (glam::DVec2::from_angle(at * on).rotate(first), false)
}

fn grid_rows(grids:&[GridLine],extension:f32)->Vec<crate::annotations::Measurement>{
    use glam::Vec2;
    // the lines by the way they run, either way round
    let way = |g: &GridLine| {
        let d = Vec2::new(g.b[0] - g.a[0], g.b[1] - g.a[1]).normalize_or_zero();
        if d.x < -1e-6 || (d.x.abs() <= 1e-6 && d.y < 0.0) { -d } else { d }
    };
    let mut groups: Vec<(Vec2, Vec<usize>)> = Vec::new();
    for (i, g) in grids.iter().enumerate() {
        let d = way(g);
        if d == Vec2::ZERO || g.is_curved() {
            continue;
        }
        match groups.iter_mut().find(|(other, _)| other.dot(d).abs() > PARALLEL) {
            Some(group) => group.1.push(i),
            None => groups.push((d, vec![i])),
        }
    }
    let mut out = Vec::new();
    let metres = |p: [f64; 2], z: f32| Vec3::new(p[0] as f32, p[1] as f32, z);
    let low = grids.iter().map(|g| g.a[2].min(g.b[2])).fold(f32::MAX, f32::min);
    for (row, _) in fanned_dimensions(grids) {
        for w in row.windows(2) {
            let apart = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            out.push(crate::annotations::Measurement { points: vec![metres(w[0], low), metres(w[1], low)], label: format!("{:.0}", apart * 1000.0) });
        }
    }
    for (dir, mut lines) in groups.into_iter().filter(|(_, lines)| lines.len() > 1) {
        let n = Vec2::new(-dir.y, dir.x);
        let across = |i: usize| Vec2::new(grids[i].a[0], grids[i].a[1]).dot(n);
        lines.sort_by(|&i, &j| across(i).total_cmp(&across(j)));
        let z = lines.iter().map(|&i| grids[i].a[2].min(grids[i].b[2])).fold(f32::MAX, f32::min);
        let Some((chain, total)) = dimension_rows(dir, &lines, grids,extension) else { continue };
        let at = |along: f32, i: usize| (dir * along + n * across(i)).extend(z);
        let label = |d: f32| format!("{:.0}", d * 1000.0);
        for pair in lines.windows(2) {
            let d = across(pair[1]) - across(pair[0]);
            if d > 0.001 {
                out.push(crate::annotations::Measurement { points: vec![at(chain, pair[0]), at(chain, pair[1])], label: label(d) });
            }
        }
        let (first, last) = (lines[0], lines[lines.len() - 1]);
        if lines.len() > 2 {
            out.push(crate::annotations::Measurement { points: vec![at(total, first), at(total, last)], label: label(across(last) - across(first)) });
        }
    }
    out
}

/// The axis of the plan (0: x, 1: y) a section runs along most, and how much it runs along it.
fn main_axis(s: &SectionView) -> (usize, f64) {
    let (along, _) = s.axes();
    let k = usize::from(along[1].abs() > along[0].abs());
    (k, along[k])
}

/// From where to where along section `s` the area of a level reaches.
fn level_run(s: &SectionView, [lo, hi]: [[f64; 2]; 2]) -> (f64, f64) {
    let (k, along) = main_axis(s);
    let (a, b) = ((lo[k] - s.from[k]) / along, (hi[k] - s.from[k]) / along);
    (a.min(b), a.max(b))
}

/// At which ends a grid line shows its bubble, as the properties pane lets one choose.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bubbles {
    bare: [bool; 2],
    language: Language,
}

impl std::fmt::Display for Bubbles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.bare {
            [false, false] => self.language.text("Aan beide einden", "At both ends"),
            [false, true] => self.language.text("Aan het begin", "At the start"),
            [true, false] => self.language.text("Aan het eind", "At the end"),
            [true, true] => self.language.text("Geen", "None"),
        })
    }
}

impl App {
    /// Whether the grid lines are drawn (not in the flipped view, whose up is another axis).
    pub fn grids_shown(&self) -> bool {
        self.show_grids && !self.flip_up
    }

    /// Which grid lines are off because their model is: the grids of several models stand in
    /// the order of the models, each model's together. Empty when none is off.
    pub(crate) fn grids_off(&self) -> Vec<bool> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        if self.models.len() < 2 || self.models.iter().all(|e| e.visible) {
            return Vec::new();
        }
        let off: Vec<bool> = self.models.iter().flat_map(|e| std::iter::repeat(!e.visible).take(e.model.project.grids.len())).collect();
        // grids added or taken away since the models were put together: whose they are is unknown
        if off.len() == model.project.grids.len() { off } else { Vec::new() }
    }

    /// Grid line `g` (the `i`-th of the scene) as it is now: where a drag or a point move of it
    /// under way has taken it, else as it stands.
    pub(crate) fn grid_as_edited(&self, i: usize, g: &GridLine) -> GridLine {
        let mut line = g.clone();
        if let Some(preview) = self.modeller.grid_drag.as_ref().and_then(|d| d.preview.get(&i)) {
            line.a[..2].copy_from_slice(&preview.start.as_vec2().to_array());
            line.b[..2].copy_from_slice(&preview.end.as_vec2().to_array());
            line.rise = preview.rise as f32;
        }
        if let Some(edit) = &self.modeller.grid_edit {
            if let Some(by) = edit.moving.as_ref().and_then(|m| m.delta()) {
                for (end, p) in [&mut line.a, &mut line.b].into_iter().enumerate() {
                    if edit.selected.contains(&(i, end)) {
                        *p = (glam::Vec3::from_array(*p) + by.as_vec3()).to_array();
                    }
                }
            }
        }
        line
    }

    /// The grid lines and levels the viewport draws, where the view shown draws them (nothing
    /// while the grid lines are off).
    pub fn datums(&self) -> Vec<Datum> {
        let Some(model) = self.model.as_ref().filter(|_| self.grids_shown() || self.levels_3d || self.picked_level_now().is_some()) else { return Vec::new() };
        // the 3D view can draw the levels without the grids
        let none: &[GridLine] = &[];
        let off = self.grids_off();
        let grids = if self.grids_shown() { model.project.grids.as_slice() } else { none }.iter().enumerate().filter(|(i, _)| !off.get(*i).copied().unwrap_or(false));
        let as_is = |(i, g): (usize, &GridLine)| {
            let line = self.grid_as_edited(i, g);
            Datum { clipped: None, line, kind: DatumKind::Grid(i) }
        };
        let Some(view) = self.shown_view() else {
            let section=self.section.filter(|_|self.section_on);
            let mut out: Vec<Datum> = grids.map(as_is).filter_map(|d|match section {
                Some(b)=>clip_grid(d,b),None=>Some(d)
            }).collect();
            out.extend(self.level_outlines());
            return out;
        };
        if !self.grids_shown() || self.document.view_is_schedule(view) || self.document.view_presentation(view)["grids"] == false {
            return Vec::new();
        }
        // a view that says itself how they look: each as far as it draws it
        if let Some(lines) = self.own_look().map(|view| self.run_datums(view)) {
            return lines;
        }
        if let Some(plan) = self.document.plan(view) {
            // in front of the cut as the plan looks: above it, or below it in a ceiling plan
            let Some(cut) = self.document.cut_height(plan) else { return Vec::new() };
            let z = if plan.kind.seen_from_below() {
                cut as f32 - IN_FRONT
            } else if plan.kind.looks_up() {
                // seen from above while it looks up: over the top of what it shows
                (cut + plan.depth) as f32 + IN_FRONT
            } else {
                cut as f32 + IN_FRONT
            };
            return grids.map(as_is).map(|mut d| {
                (d.line.a[2], d.line.b[2]) = (z, z);
                d
            }).collect();
        }
        self.document.section(view).map(|s| self.section_datums(s, &model.project.grids)).unwrap_or_default()
    }

    /// The area a level covers in plan while it says none itself: a metre around the grids (or the
    /// model), its lower left and upper right corner.
    pub(crate) fn usual_level_area(&self) -> Option<[[f64; 2]; 2]> {
        let world = self.world_bounds()?;
        // around the grids where the model has them (a model can hold its whole neighbourhood),
        // else around the model
        let ends: Vec<[f32; 3]> = self.model.as_ref().map(|m| m.project.grids.iter().flat_map(|g| g.points()).collect()).unwrap_or_default();
        let (lo, hi) = if ends.len() >= 4 {
            ends.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
        } else {
            ([world.min[0], world.min[1]], [world.max[0], world.max[1]])
        };
        Some([lo.map(|v| f64::from(v) - 1.0), hi.map(|v| f64::from(v) + 1.0)])
    }

    /// The corners in 3D of the level picked, to fill its area lightly.
    pub fn picked_level_areas(&self) -> Vec<[Vec3; 4]> {
        let Some(level) = self.picked_level_now().filter(|_| self.shown_view().is_none()) else { return Vec::new() };
        let Some([lo, hi]) = level.area.or_else(|| self.usual_level_area()) else { return Vec::new() };
        vec![[[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]].map(|[x, y]| Vec3::new(x as f32, y as f32, level.elevation as f32))]
    }

    /// The levels in the 3D view, when they are asked for (and always the one picked): each the
    /// rectangle of its area at its height, its front and back with a level mark at both ends (so
    /// each corner has one), its sides plain.
    pub(crate) fn level_outlines(&self) -> Vec<Datum> {
        let picked = self.picked_level_now().map(|l| l.path.clone());
        if !self.levels_3d && picked.is_none() {
            return Vec::new();
        }
        let Some(usual) = self.usual_level_area() else { return Vec::new() };
        let mut out = Vec::new();
        for level in self.document.levels().iter().filter(|l| self.levels_3d || picked.as_ref() == Some(&l.path)) {
            let [[x0, y0], [x1, y1]] = level.area.unwrap_or(usual).map(|c| c.map(|v| v as f32));
            let z = level.elevation as f32;
            let line = |a: [f32; 2], b: [f32; 2], kind| Datum { clipped: None, line: GridLine { name: level.name.clone(), a: [a[0], a[1], z], b: [b[0], b[1], z], rise: 0.0, bare: [false; 2] }, kind };
            out.push(line([x0, y0], [x1, y0], DatumKind::Level(level.elevation)));
            out.push(line([x0, y1], [x1, y1], DatumKind::Level(level.elevation)));
            out.push(line([x0, y0], [x0, y1], DatumKind::Outline));
            out.push(line([x1, y0], [x1, y1], DatumKind::Outline));
        }
        out
    }

    /// The distances between the grid lines, for the 3D view, when they are asked for.
    pub fn grid_dimensions(&self) -> Vec<crate::annotations::Measurement> {
        match self.model.as_ref().filter(|_| self.grid_dims && self.grids_shown() && self.shown_view().is_none()) {
            Some(_) if self.section_on && self.section.is_some() => {
                let shown:Vec<_>=self.datums().into_iter().filter(|d|matches!(d.kind,DatumKind::Grid(_))).map(|d|d.line).collect();
                grid_rows(&shown,0.)
            }
            Some(model) => {
                let off = self.grids_off();
                if off.is_empty() {
                    grid_dimensions(&model.project.grids)
                } else {
                    let shown: Vec<GridLine> = model.project.grids.iter().zip(&off).filter(|(_, off)| !**off).map(|(g, _)| g.clone()).collect();
                    grid_dimensions(&shown)
                }
            }
            None => Vec::new(),
        }
    }

    /// What the heads seen depend on: the camera, the model and what of it is shown. None where
    /// no heads are left out (the option off, no grids, a view's tab, the exploded view).
    pub(crate) fn heads_key(&self) -> Option<(crate::viewport::camera::Camera, u64, (f32, f32), usize, usize)> {
        let model = self.model.as_ref().filter(|m| self.grid_heads_hidden && (self.grids_shown() || self.levels_3d) && self.shown_view().is_none() && !self.explode_on && (!m.project.grids.is_empty() || self.levels_3d))?;
        // what is drawn is part of it: the dimensions and the levels switch on and off
        let drawn = self.visible.iter().filter(|v| **v).count() * 4 + usize::from(self.grid_dims) * 2 + usize::from(self.levels_3d);
        // (the level picked shows its area, how far it reaches included)
        let drawn = self.picked_level_now().into_iter().flat_map(|l| l.area.into_iter().flatten().flatten().chain([l.elevation])).fold(drawn, |key, x| key.rotate_left(7) ^ x.to_bits() as usize);
        let drawn=self.section.filter(|_|self.section_on).map_or(drawn,|b|{
            b.min.to_array().into_iter().chain(b.max.to_array()).chain(b.pivot.to_array()).chain([b.turn])
                .fold(drawn,|key,x|key.rotate_left(7) ^ x.to_bits() as usize)
        });
        Some((self.camera, model.id, self.viewport_size, std::sync::Arc::as_ptr(&self.hidden) as usize, drawn))
    }

    /// Whether the heads seen are to be worked out again: the view changed since.
    pub fn heads_stale(&self) -> bool {
        self.heads_key() != self.heads_seen.0
    }

    /// Works out which heads of the grid lines are seen in the 3D view: one whose end of the
    /// line lies behind the model, as the camera looks, is not. Only when the view changed.
    pub fn update_heads_seen(&mut self) {
        let Some(key) = self.heads_key() else {
            self.heads_seen = (None, Vec::new());
            self.marks_seen = (Vec::new(), Vec::new());
            return;
        };
        let Some(model) = self.model.clone().filter(|_| self.heads_seen.0 != Some(key)) else { return };
        let (width, height) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let view_proj = self.camera.view_proj(width / height);
        let margin = 0.01 * self.camera.distance;
        // whether a place (world) is seen: nothing of the model lies before it as the camera looks
        let seen_at = |app: &mut App, world: Vec3| -> bool {
            let clip = view_proj * world.extend(1.0);
            if clip.w <= 1e-6 {
                return true;
            }
            let (x, y) = (clip.x / clip.w, clip.y / clip.w);
            x.abs() > 1.0 || y.abs() > 1.0 || !app.stands_before(&model, view_proj, x, y, world, margin)
        };
        let mut steps = crate::frame_log::steps("the heads seen");
        let mut seen=vec![[false;2];model.project.grids.len()];
        for d in self.datums() {
            if let DatumKind::Grid(i)=d.kind {
                seen[i]=[d.line.a,d.line.b].map(|p|seen_at(self,Vec3::from_array(p)));
            }
        }
        steps.done("grids");
        // a dimension by its middle, a level's marks by the ends of its line
        let dims: Vec<Vec3> = self.grid_dimensions().iter().filter_map(|d| Some((*d.points.first()? + *d.points.last()?) / 2.0)).collect();
        steps.done("where the dimensions are");
        let dims_seen = dims.into_iter().map(|p| seen_at(self, p)).collect();
        steps.done("dimensions");
        let levels: Vec<[Vec3; 2]> = self.level_outlines().iter().filter(|d| matches!(d.kind, DatumKind::Level(_))).map(|d| [Vec3::from_array(d.line.a), Vec3::from_array(d.line.b)]).collect();
        let levels_seen = levels.iter().map(|ends| ends.map(|p| seen_at(self, p))).collect();
        steps.done("levels");
        self.heads_seen = (Some(key), seen);
        self.marks_seen = (dims_seen, levels_seen);
    }

    /// A section's datum lines, just in front of its cut: the grids it crosses (within their
    /// length and its crop), upright from the bottom to the top of the model and its levels; the
    /// levels across the model's width along it, 1 m past it on both sides (or its crop).
    pub(crate) fn section_datums(&self, s: &SectionView, grids: &[GridLine]) -> Vec<Datum> {
        // (an isometric view and a level section show no grid lines and no levels)
        let Some(world) = self.world_bounds().filter(|_| s.is_upright()) else { return Vec::new() };
        let (along, n) = s.axes();
        let u_of = |x: f64, y: f64| (x - s.from[0]) * along[0] + (y - s.from[1]) * along[1];
        let levels = self.document.levels();
        let (u0, u1, v0, v1) = match s.crop {
            Some((lo, hi)) => (lo[0], hi[0], lo[1], hi[1]),
            None => {
                let us = [world.min[0], world.max[0]].into_iter().flat_map(|x| [world.min[1], world.max[1]].map(|y| u_of(x as f64, y as f64)));
                let (lo, hi) = us.fold((f64::MAX, f64::MIN), |(lo, hi), u| (lo.min(u), hi.max(u)));
                let low = levels.iter().map(|l| l.elevation).fold(world.min[2] as f64, f64::min);
                let high = levels.iter().map(|l| l.elevation).fold(world.max[2] as f64, f64::max);
                (lo - 1.0, hi + 1.0, low, high)
            }
        };
        let back = IN_FRONT as f64;
        let at = |u: f64, z: f64| [(s.from[0] + along[0] * u - n[0] * back) as f32, (s.from[1] + along[1] * u - n[1] * back) as f32, z as f32];
        let mut out = Vec::new();
        for (i, g) in grids.iter().enumerate() {
            for u in grid_crossings(s, along, g).into_iter().filter(|u| (u0..=u1).contains(u)) {
            out.push(Datum { clipped: None, line: GridLine { name: g.name.clone(), a: at(u, v0), b: at(u, v1), rise: 0.0, bare: [false; 2] }, kind: DatumKind::Grid(i) });
            }
        }
        let written = crate::drawing::view_look::writes(self.document.view_presentation(&s.path), "levels");
        for level in levels.iter().filter(|l| written && (v0 - 1e-6..=v1 + 1e-6).contains(&l.elevation)) {
            // as far as its area reaches along the section, within its crop
            let (from, to) = match level.area {
                Some(area) => {
                    let (a, b) = level_run(s, area);
                    if s.crop.is_some() { (a.max(u0), b.min(u1)) } else { (a, b) }
                }
                None => (u0, u1),
            };
            let (from, to) = if to > from { (from, to) } else { (u0, u1) };
            out.push(Datum { clipped: None, line: GridLine { name: level.name.clone(), a: at(from, level.elevation), b: at(to, level.elevation), rise: 0.0, bare: [false; 2] }, kind: DatumKind::Level(level.elevation) });
        }
        out
    }

    /// An end of the line of level `level` on section `view` is put at `u` along the section (the
    /// right one, or the left): its area reaches that far. One step to take back.
    pub fn set_level_end(&mut self, view: &str, level: &str, right: bool, u: f64) {
        let Some(s) = self.document.section(view).cloned().filter(|_| u.is_finite()) else { return };
        let Some((name, own)) = self.document.level(level).map(|l| (l.name.clone(), l.area)) else { return };
        // a view that says itself how far its levels run: only there
        if crate::signs::has_look(&self.document, view) {
            let runs = crate::signs::runs(&self.document, view, &self.view_datums(view));
            if let Some(run) = runs.iter().find(|r| r.level.is_some() && r.name == name) {
                let end = usize::from(right);
                self.document.set_runs(view, &[run.moved(end, u - run.ends[end][0])]);
            }
            return;
        }
        // where its line runs now
        let Some(now) = self.view_datums(view).into_iter().find(|d| d.level.is_some() && d.name == name) else { return };
        let Some(mut area) = own.or_else(|| self.usual_level_area()) else { return };
        let (from, to) = (now.a[0].min(now.b[0]), now.a[0].max(now.b[0]));
        let (from, to) = if right { (from, u) } else { (u, to) };
        // (a level keeps some length)
        if to - from < 0.1 {
            return;
        }
        let (k, along) = main_axis(&s);
        let place = |u: f64| s.from[k] + along * u;
        let (a, b) = (place(from), place(to));
        (area[0][k], area[1][k]) = (a.min(b), a.max(b));
        if self.document.set_level_area(level, Some(area)) {
            self.modeller.touched = true;
        }
    }

    /// Whether a view's tab shows it as on its sheet. Turned into perspective it is no sheet any
    /// more: the 3D view then draws its lines, which follow the camera without being made again.
    pub fn on_paper(&self) -> bool {
        self.drawing_on_paper && self.camera.ortho
    }

    /// The grid under viewport point (x, y) of a viewport of width x height, unless a triangle
    /// lies clearly in front of its line there (`triangle`: the world point of the triangle the
    /// same click hits); `None` while the grid lines are not drawn.
    pub fn grid_under(&self, x: f32, y: f32, width: f32, height: f32, triangle: Option<Vec3>) -> Option<usize> {
        // where nothing else is hit a grid line is meant, also from a little further off
        let reach = if triangle.is_none() { crate::annotations::PICK_FREE } else { crate::annotations::PICK };
        self.grid_within(x, y, width, height, triangle, reach)
    }

    /// [`Self::grid_under`], with how far from the line still counts (pixels).
    pub fn grid_within(&self, x: f32, y: f32, width: f32, height: f32, triangle: Option<Vec3>, reach: f32) -> Option<usize> {
        // a view on paper draws its lines and bubbles at the size of the paper
        if self.on_paper() && self.shown_view().is_some() || self.own_look().is_some() {
            let marks = self.marks_layer(self.theme.palette(), crate::app::standalone_language())?;
            let name = marks.grid_at(&marks.screen(iced::Rectangle::new(Point::ORIGIN, iced::Size::new(width, height))), Point::new(x, y), reach)?;
            return self.model.as_ref()?.project.grids.iter().position(|g| g.name == name);
        }
        let datums = self.datums();
        let view_proj = self.camera.view_proj(width / height);
        crate::annotations::grid_at(&view_proj, (width, height), &datums, Point::new(x, y), reach, self.not_behind(triangle))
    }

    /// The level (its path) whose line a click on viewport point (x, y) takes in a section: the
    /// level lines of a section are the document's own, so what is picked is the level to change.
    /// `None` outside a section of the Modeller, or where a triangle lies clearly in front.
    pub fn level_under(&self, x: f32, y: f32, width: f32, height: f32, triangle: Option<Vec3>) -> Option<String> {
        // (in 3D the levels are picked by the edge of their area)
        if !self.modeller.in_modeller || !self.shown_view().map_or(self.levels_3d, |v| self.document.section(v).is_some()) {
            return None;
        }
        let reach = if triangle.is_none() { crate::annotations::PICK_FREE } else { crate::annotations::PICK };
        let view_proj = self.camera.view_proj(width / height);
        let elevation = crate::annotations::level_at(&view_proj, (width, height), &self.datums(), Point::new(x, y), reach, self.not_behind(triangle))?;
        self.document.levels().iter().find(|l| (l.elevation - elevation).abs() < 1e-6).map(|l| l.path.clone())
    }

    /// Picks grid `g` (`None`: no grid) instead of the elements selected.
    pub fn pick_grid(&mut self, g: Option<usize>) {
        self.sel.clear();
        self.selection_changed();
        self.set_structural_selection(Vec::new());
        self.picked_grid = g;
        self.modeller.grid_name = None;
        self.more_grids.clear();
    }

    /// The grid lines of the modelled project as the viewport draws them: at the lowest level.
    pub fn modelled_grid_lines(&self) -> Vec<GridLine> {
        let z = self.document.levels().iter().map(|l| l.elevation).fold(f64::INFINITY, f64::min);
        let z = if z.is_finite() { z as f32 } else { 0.0 };
        self.modeller.model.grids().iter().map(|g| GridLine { name: g.name.clone(), a: [g.start.x as f32, g.start.y as f32, z + g.z_offsets[0] as f32], b: [g.end.x as f32, g.end.y as f32, z + g.z_offsets[1] as f32], rise: g.rise as f32, bare: g.bare }).collect()
    }

    /// Which modelled grid line the grid line picked in the viewport is; `None` when none is
    /// picked or it is one of an opened file.
    pub fn picked_modelled_grid(&self) -> Option<usize> {
        let picked = self.model.as_ref()?.project.grids.get(self.picked_grid?)?;
        self.modelled_grid_lines().iter().position(|g| g == picked)
    }

    /// Which modelled grid lines the grid lines picked in the viewport are; those of an opened
    /// file are left out.
    pub fn picked_modelled_grids(&self) -> Vec<usize> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        let modelled = self.modelled_grid_lines();
        self.grids_picked().into_iter().filter_map(|g| model.project.grids.get(g)).filter_map(|picked| modelled.iter().position(|g| g == picked)).collect()
    }

    /// The grid lines a selection box takes (indices among the grid lines shown): drawn to the
    /// right those that lie in it whole, drawn to the left those it touches too, as with elements.
    pub fn grids_in_box(&self, rect: (glam::Vec2, glam::Vec2), width: f32, height: f32) -> Vec<usize> {
        if !self.show_grids {
            return Vec::new();
        }
        let (width, height) = (width.max(1.0), height.max(1.0));
        let view_proj = self.camera.view_proj(width / height);
        let (lo, hi) = (rect.0.min(rect.1), rect.0.max(rect.1));
        let touching = rect.1.x < rect.0.x;
        let inside = |p: glam::Vec2| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        let on_screen = |q: [f32; 3]| {
            let c = view_proj.project_point3(glam::Vec3::from_array(q));
            (0.0..=1.0).contains(&c.z).then(|| glam::Vec2::new((c.x + 1.0) / 2.0 * width, (1.0 - c.y) / 2.0 * height))
        };
        // whether segment a-b crosses segment c-d
        let crosses = |a: glam::Vec2, b: glam::Vec2, c: glam::Vec2, d: glam::Vec2| {
            let side = |p: glam::Vec2, q: glam::Vec2, r: glam::Vec2| (q - p).perp_dot(r - p);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        let corners = [lo, glam::Vec2::new(hi.x, lo.y), hi, glam::Vec2::new(lo.x, hi.y)];
        let mut taken = Vec::new();
        for datum in self.datums() {
            let crate::annotations::DatumKind::Grid(g) = datum.kind else { continue };
            let Some(line) = datum.line.points().into_iter().map(on_screen).collect::<Option<Vec<glam::Vec2>>>() else { continue };
            let whole = line.iter().all(|p| inside(*p));
            let touched = whole || line.iter().any(|p| inside(*p)) || line.windows(2).any(|w| (0..4).any(|k| crosses(w[0], w[1], corners[k], corners[(k + 1) % 4])));
            if (whole || (touching && touched)) && !taken.contains(&g) {
                taken.push(g);
            }
        }
        taken
    }

    /// Whether every picked grid line of the modelled project is locked (and one is picked).
    pub fn picked_grids_locked(&self) -> bool {
        let indices = self.picked_modelled_grids();
        !indices.is_empty() && indices.iter().all(|&i| self.modeller.model.grid_locked(i))
    }

    /// The names of the grid lines picked, for a view drawn on paper.
    pub fn picked_grid_names(&self) -> Vec<String> {
        let Some(model) = self.model.as_ref() else { return Vec::new() };
        self.grids_picked().into_iter().filter_map(|g| model.project.grids.get(g)).map(|g| g.name.clone()).collect()
    }

    /// The grips at the ends of the grid lines picked while their ends are edited, for a plan
    /// drawn on paper: each end's place on the drawing (x, y) and whether it is selected. Locked
    /// grid lines have none.
    pub fn grid_end_grips(&self) -> Vec<([f64; 2], bool)> {
        let (Some(model), Some(edit)) = (self.model.as_ref(), self.modeller.grid_edit.as_ref()) else { return Vec::new() };
        let locked = self.locked_grid_names();
        let mut grips = Vec::new();
        for i in self.grids_picked() {
            let Some(line) = model.project.grids.get(i).filter(|g| !locked.contains(&g.name)) else { continue };
            let line = self.grid_as_edited(i, line);
            for (end, p) in [line.a, line.b].into_iter().enumerate() {
                grips.push(([f64::from(p[0]), f64::from(p[1])], edit.selected.contains(&(i, end))));
            }
        }
        grips
    }

    /// The names of the locked grid lines of the modelled project, for a view drawn on paper.
    pub fn locked_grid_names(&self) -> Vec<String> {
        self.modeller.model.grids().iter().filter(|g| g.locked).map(|g| g.name.clone()).collect()
    }

    /// The length of the picked grid lines as the field shows it: the length typed, else theirs
    /// when they have one length, else nothing.
    pub fn grid_length_text(&self) -> String {
        if let Some(typed) = &self.modeller.grid_length {
            return typed.clone();
        }
        let lengths: Vec<f64> = self.picked_modelled_grids().iter().filter_map(|&i| self.modeller.model.grids().get(i)).map(|g| g.course().length()).collect();
        match lengths.first() {
            Some(first) if lengths.iter().all(|l| (l - first).abs() < 0.0005) => format!("{:.3}", first * 1000.).trim_end_matches('0').trim_end_matches('.').to_owned(),
            _ => String::new(),
        }
    }

    /// How far the picked grid lines bow out, as the field shows it: what is typed, else theirs
    /// when it is the same (0 for straight ones), else nothing.
    pub fn grid_rise_text(&self) -> String {
        if let Some(typed) = &self.modeller.grid_rise {
            return typed.clone();
        }
        let rises: Vec<f64> = self.picked_modelled_grids().iter().filter_map(|&i| self.modeller.model.grids().get(i)).map(|g| g.rise).collect();
        match rises.first() {
            Some(first) if rises.iter().all(|r| (r - first).abs() < 0.0005) => {
                let text = format!("{:.3}", first * 1000.);
                text.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
            _ => String::new(),
        }
    }

    /// The grid lines picked, the first picked first.
    pub fn grids_picked(&self) -> Vec<usize> {
        let Some(first) = self.picked_grid else { return Vec::new() };
        let mut all = vec![first];
        for &g in &self.more_grids {
            if !all.contains(&g) {
                all.push(g);
            }
        }
        all
    }

    /// Picks grid lines `grids` beside what is selected; the first is the one whose properties
    /// show.
    pub fn set_picked_grids(&mut self, grids: Vec<usize>) {
        self.picked_grid = grids.first().copied();
        self.modeller.grid_name = None;
        self.more_grids = grids.into_iter().skip(1).collect();
    }

    /// The picked grid's properties: its name, length, direction (degrees from x, 0 to 180),
    /// elevation and ends (x, y in millimetres). For a grid line of the modelled project the length is
    /// a field (it sets the length of every grid line picked), and the lock is shown, with the
    /// button that sets it and the switch for new grid lines.
    pub fn grid_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let grid = self.model.as_ref()?.project.grids.get(self.picked_grid?)?;
        let (a, b) = (Vec3::from_array(grid.a), Vec3::from_array(grid.b));
        let along = b - a;
        let direction = along.y.atan2(along.x).to_degrees().rem_euclid(180.0);
        let end = |q: Vec3| format!("{:.0}, {:.0} mm", q.x * 1000., q.y * 1000.);
        let row = |k: &str, v: String| prop_row(p, k.to_string(), v);
        let picked = self.picked_modelled_grids();
        let modelled = self.picked_modelled_grid().is_some();
        let mut rows = column![].spacing(5);
        if let Some(edit) = &self.modeller.grid_edit {
            rows = rows.push(row(l.text("Eindpunten", "Endpoints"), edit.selected.len().to_string()));
            if let Some(by) = edit.moving.as_ref().and_then(|m| m.delta()) {
                for (axis,d) in [("ΔX",by.x),("ΔY",by.y),("ΔZ",by.z)] {
                    rows = rows.push(row(axis,format!("{:+.0} mm", d * 1000.)));
                }
            }
            if let [(index,end)] = edit.selected.as_slice() {
                let line = self.model.as_ref()?.project.grids.get(*index)?;
                let pt = Vec3::from_array([line.a,line.b][*end]);
                let by = edit.moving.as_ref().and_then(|m| m.delta()).unwrap_or_default();
                rows = rows.push(row(l.text("Naam","Name"),line.name.clone()));
                for (axis,d) in ["X","Y","Z"].into_iter().zip((pt.as_dvec3()+by).to_array()) {
                    rows = rows.push(row(axis,format!("{:.0} mm", d * 1000.)));
                }
            }
            return Some(rows.into());
        }
        if self.grids_picked().len() > 1 {
            rows = rows.push(row(l.text("Geselecteerd", "Selected"), self.grids_picked().len().to_string()));
        }
        if modelled && self.grids_picked().len() == 1 {
            // the name of one grid line is a field: Enter takes what was typed
            let label = l.text("Naam", "Name");
            let value = self.modeller.grid_name.clone().unwrap_or_else(|| grid.name.clone());
            rows = rows.push(
                iced::widget::row![
                    text(label.to_string()).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                    container(a11y::node(
                        text_input("", &value).on_input(Message::GridName).on_submit(Message::GridNameDone).size(12).padding([2, 6]),
                        a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
                    ))
                    .width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center),
            );
        } else {
            rows = rows.push(row(l.text("Naam", "Name"), grid.name.clone()));
        }
        if modelled {
            // the length of every one picked: one field
            let label = l.text("Lengte (mm)", "Length (mm)");
            let value = self.grid_length_text();
            rows = rows.push(
                iced::widget::row![
                    text(label.to_string()).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                    container(a11y::node(
                        text_input("", &value).on_input(Message::GridLength).on_submit(Message::GridLengthDone).size(12).padding([2, 6]),
                        a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
                    ))
                    .width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center),
            );
        } else {
            rows = rows.push(row(l.text("Lengte", "Length"), format!("{:.0} mm", if grid.is_curved() { grid.course().length() } else { f64::from(along.length()) } * 1000.)));
        }
        if modelled {
            // straight, or curved: how far the middle of it lies out of the straight line
            let label = l.text("Pijl van de boog (mm)", "Rise of the arc (mm)");
            let value = self.grid_rise_text();
            rows = rows.push(
                iced::widget::row![
                    text(label.to_string()).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                    container(a11y::node(
                        text_input("0", &value).on_input(Message::GridRise).on_submit(Message::GridRiseDone).size(12).padding([2, 6]),
                        a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
                    ))
                    .width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        if let Some((_, radius)) = grid.course().circle() {
            rows = rows.push(row(l.text("Straal", "Radius"), format!("{:.0} mm", radius * 1000.)));
        }
        if modelled {
            let label = l.text("Bollen", "Bubbles");
            let bare: Vec<[bool; 2]> = picked.iter().filter_map(|&i| self.modeller.model.grids().get(i)).map(|g| g.bare).collect();
            let now = bare.first().filter(|first| bare.iter().all(|b| b == *first)).map(|b| Bubbles { bare: *b, language: l });
            let list = [[false, false], [false, true], [true, false], [true, true]].map(|bare| Bubbles { bare, language: l }).to_vec();
            rows = rows.push(
                iced::widget::row![
                    text(label.to_string()).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                    container(a11y::menu::pick_list(list, now, |b| Message::GridBubbles(b.bare)).label(label).text_size(12).padding([2, 6]).width(Length::Fill)).width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center),
            );
        }
        rows = rows
            .push(row(l.text("Richting", "Direction"), format!("{direction:.1}°")))
            .push(row(l.text("Hoogte", "Elevation"), if a.z == b.z { format!("{:+.0} mm", a.z * 1000.) } else { format!("{:+.0} → {:+.0} mm", a.z * 1000., b.z * 1000.) }))
            .push(row(l.text("Begin", "Start"), end(a)))
            .push(row(l.text("Eind", "End"), end(b)));
        if let Some(side) = self.run_heads_choice(p, l) {
            rows = rows.push(side);
        }
        if modelled {
            let locked = picked.iter().filter(|&&i| self.modeller.model.grid_locked(i)).count();
            let state = match locked {
                0 => l.text("Nee", "No").to_string(),
                n if n == picked.len() => l.text("Ja", "Yes").to_string(),
                n => format!("{n} / {}", picked.len()),
            };
            let all = self.picked_grids_locked();
            let press = |label: &'static str, on: bool, message: Message| {
                a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(on, s)).on_press(message), a11y::Role::Button, label)
            };
            let toggle = if all { l.text("Ontgrendelen", "Unlock") } else { l.text("Vergrendelen", "Lock") };
            rows = rows
                .push(row(l.text("Vergrendeld", "Locked"), state))
                .push(press(toggle, false, Message::GridLock))
                .push(press(l.text("Nieuwe stramienen vergrendelen", "Lock new grid lines"), self.modeller.lock_new_grids, Message::GridLockNew(!self.modeller.lock_new_grids)));
        }
        Some(rows.into())
    }
}

#[cfg(test)]
mod box_grids {
    use super::*;
    use crate::section::SectionBox;

    #[test]
    fn box_clips_crossings_in_local_coordinates_and_keeps_model_indices() {
        let b=SectionBox{min:Vec3::new(-2.,-3.,-1.),max:Vec3::new(2.,3.,1.),turn:0.61,pivot:Vec3::new(4.,2.,0.)};
        let datum=|x:f32,z:f32|Datum{kind:DatumKind::Grid(5),clipped:None,line:GridLine{name:"A".into(),
            a:b.to_world(Vec3::new(x,-10.,z)).to_array(),b:b.to_world(Vec3::new(x,10.,z)).to_array(), rise: 0.0, bare: [false; 2]}};
        assert!(clip_grid(datum(4.,0.),b).is_none());
        assert!(clip_grid(datum(1.,2.),b).is_none());
        let d=clip_grid(datum(1.,0.),b).unwrap();
        assert_eq!(d.kind,DatumKind::Grid(5));
        assert_eq!(d.clipped,Some([true,true]));
        assert!((b.to_local(Vec3::from_array(d.line.a)).y+3.).abs()<1e-5);
        assert!((b.to_local(Vec3::from_array(d.line.b)).y-3.).abs()<1e-5);
        let lines=[-1.,0.,1.,12.].into_iter().filter_map(|x|clip_grid(datum(x,0.),b).map(|d|d.line)).collect::<Vec<_>>();
        let dims=grid_rows(&lines,0.);
        assert_eq!(dims.len(),3);
        assert!(dims.iter().flat_map(|m|&m.points).all(|p|b.contains(*p)));
    }
}
