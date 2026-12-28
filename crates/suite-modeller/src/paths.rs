//! Tools that take their clicks along a path or on a wall: a railing along the points clicked, a
//! ramp of runs with a landing at every turn, and a profile or a groove along the side of a wall.
//!
//! A railing is a row of balustrades of the library's railing type, one per stretch, placed as
//! it is clicked. A ramp is made when its path is ended (Enter, or a click on its last point):
//! every stretch is a run, every point between two a landing as wide as the ramp, and the rise
//! to the level above is shared out over the runs by their length, so all are equally steep. A
//! wall profile is a member along the side of the wall that was clicked; a groove is a slot
//! recess in that side over the wall's length.

use crate::app::kinds::modeller::base::{PathKind, PathTool};
use crate::app::App;
use crate::ext::modeller::*;
use crate::sketch::{RAMP_RISE, RAMP_WIDTH};
use crate::ModelTool;
use bim_core::element::Slope;
use bim_core::{ElementId, LinearDef, PlanarDef, PlanarForm, PointDef, ProfileDef, Shape, SlabRole};
use glam::{DVec2, DVec3};
use openaec_ui::Language;

/// How high a railing stands and how thick it is, where the library has no railing type (metres).
pub const RAILING_HEIGHT: f64 = 1.0;
pub const RAILING_THICKNESS: f64 = 0.05;
/// The library's railing type.
pub const RAILING_TYPE: &str = "object.railing";
/// How high above the wall's base a profile or a groove along it lies, and its section: how far
/// it stands out of the wall (or goes into it) and how high it is (metres).
pub const SWEEP_HEIGHT: f64 = 0.9;
pub const SWEEP_SIZE: [f64; 2] = [0.03, 0.08];
pub const REVEAL_SIZE: [f64; 2] = [0.015, 0.02];
/// How near the axis of a wall a click still means that wall, beyond half its thickness (metres).
const NEAR_WALL: f64 = 0.5;
/// A ramp this long for every metre it rises is as steep as one to walk or wheel up may be.
const GENTLEST: f64 = 12.0;
/// Two clicks this near are one point (metres).
const SAME: f64 = 0.05;
/// A stretch that leaves less than this between its landings is all landing (metres).
const SHORTEST_RUN: f64 = 0.3;

/// The corners of the convex outline about `points`, anticlockwise.
pub fn hull(points: &[DVec2]) -> Vec<DVec2> {
    let mut all = points.to_vec();
    all.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    all.dedup_by(|a, b| a.distance(*b) < 1e-9);
    if all.len() < 3 {
        return all;
    }
    let turn = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    let half = |from: &mut dyn Iterator<Item = DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for p in from {
            while out.len() >= 2 && turn(out[out.len() - 2], out[out.len() - 1], p) <= 1e-12 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut lower = half(&mut all.iter().copied());
    lower.extend(half(&mut all.iter().rev().copied()));
    lower
}

/// A part of a ramp along a path: a run that rises from `from` to `to`, or a landing.
#[derive(Debug, Clone, PartialEq)]
pub enum RampPart {
    /// Its outline (anticlockwise, its last edge the lower end), the height of its lower end
    /// above the level and how far it rises.
    Run { outline: Vec<DVec2>, base: f64, rise: f64, length: f64 },
    /// Its outline and its height above the level.
    Landing { outline: Vec<DVec2>, at: f64 },
}

/// The runs and landings of a ramp `width` wide along `path` that rises `rise` in all: a run
/// along every stretch, a landing as wide as the ramp at every point between two, and the rise
/// shared out over the runs by their length. A stretch too short to hold a run between its
/// landings is all landing. None for a path without a run.
pub fn ramp_parts(path: &[DVec2], width: f64, rise: f64) -> Option<Vec<RampPart>> {
    let mut points: Vec<DVec2> = Vec::new();
    for p in path {
        if points.last().is_none_or(|q| q.distance(*p) >= SAME) {
            points.push(*p);
        }
    }
    let n = points.len();
    if n < 2 {
        return None;
    }
    let half = width / 2.0;
    // every stretch: the run it holds between the landings at its ends, when it holds one
    let runs: Vec<Option<(DVec2, DVec2)>> = (0..n - 1)
        .map(|i| {
            let (a, b) = (points[i], points[i + 1]);
            let way = (b - a).normalize();
            let (from, to) = (a + way * if i > 0 { half } else { 0.0 }, b - way * if i + 2 < n { half } else { 0.0 });
            ((to - from).dot(way) >= SHORTEST_RUN).then_some((from, to))
        })
        .collect();
    let total: f64 = runs.iter().flatten().map(|(a, b)| a.distance(*b)).sum();
    if total < SHORTEST_RUN {
        return None;
    }
    let square = |at: DVec2, way: DVec2| {
        let (u, v) = (way * half, way.perp() * half);
        [at - u - v, at + u - v, at + u + v, at - u + v]
    };
    let mut parts = Vec::new();
    let mut height = 0.0;
    // the corners of the landing being gathered: those of every point since the last run
    let mut landing: Vec<DVec2> = Vec::new();
    for i in 0..n - 1 {
        let way = (points[i + 1] - points[i]).normalize();
        if i > 0 {
            landing.extend(square(points[i], way));
        }
        if let Some((from, to)) = runs[i] {
            let side = way.perp() * half;
            if !landing.is_empty() {
                landing.extend([from - side, from + side]);
                parts.push(RampPart::Landing { outline: hull(&landing), at: height });
                landing.clear();
            }
            let length = from.distance(to);
            let up = rise * length / total;
            parts.push(RampPart::Run { outline: vec![from - side, to - side, to + side, from + side], base: height, rise: up, length });
            height += up;
            if i + 2 < n {
                landing.extend([to - side, to + side]);
            }
        }
        if i + 2 < n {
            landing.extend(square(points[i + 1], way));
        }
    }
    Some(parts)
}

#[easy_ext::ext(PathsExt)]
pub impl App {
    /// The button of a path tool: on, or off again when it is the one that is on.
    fn toggle_path_tool(&mut self, kind: PathKind) {
        let on = self.modeller.path.as_ref().is_none_or(|p| p.kind != kind);
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.refusal = None;
        self.modeller.cursor = None;
        self.modeller.path = on.then(|| PathTool { kind, points: Vec::new(), aim: None });
    }

    /// Escape while a path tool is on: the path begun is let go first, then the tool.
    fn path_escape(&mut self) -> bool {
        match &mut self.modeller.path {
            Some(path) if !path.points.is_empty() => path.points.clear(),
            Some(_) => self.modeller.path = None,
            None => return false,
        }
        true
    }

    /// Enter while a path tool is on: the ramp drawn so far is made; a railing ends there.
    fn path_enter(&mut self) -> bool {
        let Some(path) = self.modeller.path.clone() else { return false };
        match path.kind {
            PathKind::Ramp => self.make_ramp_path(&path.points),
            _ => {
                if let Some(path) = &mut self.modeller.path {
                    path.points.clear();
                }
            }
        }
        true
    }

    /// The balustrade from `from` to `to` (scene points): a panel of the library's railing type
    /// standing on the line between them.
    fn railing_shape(&self, from: DVec3, to: DVec3) -> Option<Shape> {
        let run = to.truncate() - from.truncate();
        let length = run.length();
        if length < SAME {
            return None;
        }
        let size = self.library.object_type(RAILING_TYPE).map_or([0.0, RAILING_THICKNESS, RAILING_HEIGHT], |t| t.size);
        let at = ((from.truncate() + to.truncate()) / 2.0).extend(from.z);
        Some(Shape::Point(PointDef { at, rotation: run.y.atan2(run.x), size: DVec3::new(length, size[1], size[2]), opening: None, mirrored: false, role: bim_core::PointRole::Railing }))
    }

    /// The parts of the ramp along `points` (scene points on the work plane), as shapes with
    /// whether each is a landing.
    fn ramp_path_shapes(&self, points: &[DVec3]) -> Vec<(Shape, bool)> {
        let (z, storey, _) = self.work_plane();
        let rise = if storey > 1e-6 { storey } else { RAMP_RISE };
        let path: Vec<DVec2> = points.iter().map(|p| p.truncate()).collect();
        let Some(first) = points.first() else { return Vec::new() };
        let blank = self.shape_for(ModelTool::Slab, *first, *first);
        ramp_parts(&path, RAMP_WIDTH, rise)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|part| {
                let mut shape = blank.clone();
                let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, bulges, role, slope }, .. }) = &mut shape else { return None };
                holes.clear();
                bulges.clear();
                let landing = match part {
                    RampPart::Run { outline: ring, base, rise, length } => {
                        (*outline, *top, *role) = (ring, z + base, SlabRole::Ramp);
                        *slope = Some(Slope { edge: 3, angle: (rise / length).atan() });
                        false
                    }
                    RampPart::Landing { outline: ring, at } => {
                        (*outline, *top, *role, *slope) = (ring, z + at, SlabRole::Ramp, None);
                        true
                    }
                };
                Some((shape, landing))
            })
            .collect()
    }

    /// Makes the ramp along `points`: its runs and its landings, one step to take back.
    fn make_ramp_path(&mut self, points: &[DVec3]) {
        let shapes = self.ramp_path_shapes(points);
        if shapes.is_empty() {
            return;
        }
        let (_, _, level) = self.work_plane();
        let mut made = Vec::new();
        for (shape, landing) in shapes {
            let name = if landing { "Landing" } else { self.placed_name(ModelTool::Slab, "Ramp") };
            match self.add_element(name, level.clone(), shape) {
                Ok(id) => made.push(id),
                Err(refusal) => {
                    self.modeller.refusal = Some(refusal);
                    break;
                }
            }
        }
        if !made.is_empty() {
            self.keep_model_history();
            self.select_modelled_all(&made);
        }
        if let Some(path) = &mut self.modeller.path {
            path.points.clear();
        }
    }

    /// The wall whose side lies nearest plan point `p`, and which side: its id, and +1 for the
    /// side to the left of the way it runs, -1 for the other.
    fn wall_side_near(&self, p: DVec2) -> Option<(ElementId, f64)> {
        let grid = self.modeller.model.grid;
        let mut best: Option<(f64, ElementId, f64)> = None;
        for e in self.modeller.model.iter() {
            let Shape::Planar(def @ PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) = e.shape_in_project(&grid) else { continue };
            let Some(way) = (end - start).try_normalize() else { continue };
            let (along, across) = ((p - start).dot(way), (p - start).dot(way.perp()));
            if along < 0.0 || along > start.distance(end) || across.abs() > def.total_thickness() / 2.0 + NEAR_WALL {
                continue;
            }
            if best.is_none_or(|(least, ..)| across.abs() < least) {
                best = Some((across.abs(), e.id, if across >= 0.0 { 1.0 } else { -1.0 }));
            }
        }
        best.map(|(_, id, side)| (id, side))
    }

    /// The wall at (x, y) of the view and the side of it that is meant: that of its face under
    /// the cursor, else (a plan, beside the wall) the side nearest on the work plane.
    fn wall_aimed(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(ElementId, f64)> {
        let grid = self.modeller.model.grid;
        let on = self.cast_in_hit(x, y, width, height).and_then(|hit| match self.modeller.model.get(hit.host)?.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => Some((hit.host, if (end - start).perp_dot(hit.point.truncate() - start) >= 0.0 { 1.0 } else { -1.0 })),
            _ => None,
        });
        on.or_else(|| self.wall_side_near(self.plane_point(x, y, width, height, self.work_plane().0)?.truncate()))
    }

    /// The cursor moved while a tool that aims at a wall is on. False when none is.
    fn path_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if !self.modeller.path.as_ref().is_some_and(|p| matches!(p.kind, PathKind::Sweep | PathKind::Reveal)) {
            return false;
        }
        let aim = self.wall_aimed(x, y, width, height);
        (self.modeller.cursor, self.modeller.snap_mark) = (self.plane_point(x, y, width, height, self.work_plane().0), None);
        if let Some(path) = &mut self.modeller.path {
            path.aim = aim;
        }
        true
    }

    /// The profile along side `side` of wall `id`, of section `size`: a member that lies
    /// against it, [`SWEEP_HEIGHT`] above its base.
    fn sweep_shape(&self, id: ElementId, side: f64, size: [f64; 2]) -> Option<Shape> {
        let grid = self.modeller.model.grid;
        let Shape::Planar(def @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) = self.modeller.model.get(id)?.shape_in_project(&grid) else { return None };
        let out = (end - start).try_normalize()?.perp() * side * (def.total_thickness() / 2.0 + size[0] / 2.0);
        let z = base + SWEEP_HEIGHT.min(height - size[1]).max(size[1] / 2.0);
        Some(Shape::Linear(LinearDef { start: (start + out).extend(z), end: (end + out).extend(z), profile: ProfileDef::Rectangle { width: size[0], height: size[1] }, roll: 0.0, role: Default::default() }))
    }

    /// The groove in side `side` of wall `id`: a slot recess that opens at the wall's start and
    /// reaches over its whole length, [`SWEEP_HEIGHT`] above its base.
    fn reveal_element(&self, id: ElementId, side: f64, name: &str) -> Result<bim_core::Element, bim_core::Refusal> {
        let grid = self.modeller.model.grid;
        let wall = self.modeller.model.get(id).ok_or(bim_core::Refusal::ZeroLength)?;
        let Shape::Planar(def @ PlanarDef { form: PlanarForm::Wall { start, end, base, height }, .. }) = wall.shape_in_project(&grid) else { return Err(bim_core::Refusal::ZeroLength) };
        let way = (end - start).try_normalize().ok_or(bim_core::Refusal::ZeroLength)?;
        let normal = way.perp() * side;
        let z = base + SWEEP_HEIGHT.min(height - REVEAL_SIZE[1]).max(REVEAL_SIZE[1]);
        let point = (start + normal * (def.total_thickness() / 2.0)).extend(z);
        let hit = bim_core::FaceHit { host: id, point, normal: normal.extend(0.0) };
        // its width along the edge it opens at (upright), how far it reaches in, and its depth
        let size = DVec3::new(REVEAL_SIZE[1], start.distance(end), REVEAL_SIZE[0]);
        self.modeller.model.recess_at(&grid, bim_core::CastInKind::Slot, size, Default::default(), &hit, name, wall.level.clone())
    }

    /// A click at (x, y) while a path tool is on. False when none is, so the click is another's.
    fn path_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(path) = self.modeller.path.clone() else { return false };
        self.modeller.refusal = None;
        let (z, _, level) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return true };
        match path.kind {
            PathKind::Sweep | PathKind::Reveal => {
                let Some((wall, side)) = self.wall_aimed(x, y, width, height) else { return true };
                let made = if path.kind == PathKind::Sweep {
                    let Some(shape) = self.sweep_shape(wall, side, SWEEP_SIZE) else { return true };
                    let level = self.modeller.model.get(wall).and_then(|w| w.level.clone());
                    self.add_element("Wall sweep", level, shape)
                } else {
                    self.reveal_element(wall, side, "Reveal").and_then(|e| self.modeller.model.add(e)).inspect(|_| self.show_modelled())
                };
                match made {
                    Ok(id) => {
                        self.keep_model_history();
                        self.select_modelled(id);
                    }
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
            }
            PathKind::Railing => {
                let p = self.snapped(p, x, y, width, height);
                if let Some(from) = path.points.last().copied() {
                    let Some(shape) = self.railing_shape(from, p) else { return true };
                    match self.add_element("Railing", level, shape) {
                        Ok(id) => {
                            if self.library.object_type(RAILING_TYPE).is_some() {
                                if let Some(e) = self.modeller.model.get(id).cloned() {
                                    let typed = bim_core::Element { object_type: Some(RAILING_TYPE.to_string()), ..e };
                                    let _ = self.modeller.model.replace(typed);
                                    self.show_modelled();
                                }
                            }
                            self.keep_model_history();
                            self.select_modelled(id);
                        }
                        Err(refusal) => {
                            self.modeller.refusal = Some(refusal);
                            return true;
                        }
                    }
                }
                if let Some(path) = &mut self.modeller.path {
                    path.points.push(p);
                }
                self.modeller.cursor = Some(p);
            }
            PathKind::Ramp => {
                let p = self.snapped(p, x, y, width, height);
                // a click on the last point ends the path
                if path.points.last().is_some_and(|q| q.truncate().distance(p.truncate()) < SAME) {
                    self.make_ramp_path(&path.points);
                    return true;
                }
                if let Some(path) = &mut self.modeller.path {
                    path.points.push(p);
                }
                self.modeller.cursor = Some(p);
            }
        }
        true
    }

    /// The shapes a path tool would make with the cursor where it is, to show before the click.
    fn path_preview(&self) -> Vec<Shape> {
        let (Some(path), Some(cursor)) = (&self.modeller.path, self.modeller.cursor) else { return Vec::new() };
        match path.kind {
            PathKind::Railing => path.points.last().and_then(|from| self.railing_shape(*from, cursor)).into_iter().collect(),
            PathKind::Ramp => {
                let mut points = path.points.clone();
                points.push(cursor);
                self.ramp_path_shapes(&points).into_iter().map(|(shape, _)| shape).collect()
            }
            // (a groove shows as a strip on the face it would go into)
            PathKind::Sweep | PathKind::Reveal => path.aim.and_then(|(wall, side)| self.sweep_shape(wall, side, if path.kind == PathKind::Sweep { SWEEP_SIZE } else { REVEAL_SIZE })).into_iter().collect(),
        }
    }

    /// What the path tool that is on waits for, said over the view.
    fn path_hint(&self, l: Language) -> Option<String> {
        let path = self.modeller.path.as_ref()?;
        Some(match (path.kind, path.points.is_empty()) {
            (PathKind::Railing, true) => l.text("Leuning: klik waar ze begint · Esc: stoppen", "Railing: click where it starts · Esc: stop").to_string(),
            (PathKind::Railing, false) => l.text("Leuning: klik het volgende punt · Enter of Esc: klaar", "Railing: click the next point · Enter or Esc: done").to_string(),
            (PathKind::Ramp, true) => l.text("Hellingbaan met bordessen: klik het onderste eind · Esc: stoppen", "Ramp with landings: click its lower end · Esc: stop").to_string(),
            (PathKind::Ramp, false) => {
                let mut points = path.points.clone();
                points.extend(self.modeller.cursor);
                let run: f64 = self.ramp_path_shapes(&points).iter().filter(|(_, landing)| !landing).filter_map(|(shape, _)| match shape {
                    Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => Some(outline[0].distance(outline[1])),
                    _ => None,
                }).sum();
                let (_, storey, _) = self.work_plane();
                let rise = if storey > 1e-6 { storey } else { RAMP_RISE };
                let said = l.text("Hellingbaan met bordessen: klik het volgende knikpunt · Enter of klik het laatste punt nog eens: maken", "Ramp with landings: click the next turn · Enter or click the last point again: make it");
                // (steeper than 1 : 12 is no ramp to walk or wheel up: it says so)
                let steep = if run / rise < GENTLEST { format!(" · {}", l.text("steiler dan 1:12", "steeper than 1:12")) } else { String::new() };
                if run > SAME { format!("{said} · {rise:.2} m · 1:{:.1} ({:.1}%){steep}", run / rise, 100.0 * rise / run) } else { said.to_string() }
            }
            (PathKind::Sweep, _) => l.text("Wandprofiel: klik op de zijde van een wand · Esc: stoppen", "Wall sweep: click on the side of a wall · Esc: stop").to_string(),
            (PathKind::Reveal, _) => l.text("Wandgroef: klik op de zijde van een wand · Esc: stoppen", "Wall reveal: click on the side of a wall · Esc: stop").to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(ring: &[DVec2]) -> f64 {
        (0..ring.len()).map(|k| ring[k].perp_dot(ring[(k + 1) % ring.len()])).sum::<f64>() / 2.0
    }

    #[test]
    fn a_hull_is_anticlockwise_and_leaves_out_what_lies_inside() {
        let p = DVec2::new;
        let ring = hull(&[p(0.0, 0.0), p(2.0, 0.0), p(1.0, 0.5), p(2.0, 2.0), p(0.0, 2.0), p(1.0, 0.0)]);
        assert_eq!(ring.len(), 4, "{ring:?}");
        assert!((area(&ring) - 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_straight_ramp_is_one_run_that_takes_all_the_rise() {
        let parts = ramp_parts(&[DVec2::ZERO, DVec2::new(12.0, 0.0)], 1.2, 1.0).unwrap();
        assert_eq!(parts.len(), 1);
        let RampPart::Run { base, rise, length, .. } = &parts[0] else { panic!("{parts:?}") };
        assert!(base.abs() < 1e-9 && (rise - 1.0).abs() < 1e-9 && (length - 12.0).abs() < 1e-9);
    }

    #[test]
    fn a_ramp_round_a_corner_has_a_square_landing_and_runs_equally_steep() {
        let p = DVec2::new;
        let parts = ramp_parts(&[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0)], 1.2, 2.8).unwrap();
        assert_eq!(parts.len(), 3, "{parts:?}");
        let (RampPart::Run { rise: first, length: a, outline: low, .. }, RampPart::Landing { outline, at }, RampPart::Run { base, rise: second, length: b, .. }) = (&parts[0], &parts[1], &parts[2]) else { panic!("{parts:?}") };
        // the runs stop half a width short of the corner; the landing is the square about it
        assert!((a - 9.4).abs() < 1e-9 && (b - 4.4).abs() < 1e-9);
        assert!((area(outline) - 1.44).abs() < 1e-9 && outline.len() == 4, "{outline:?}");
        assert!(area(low) > 0.0, "anticlockwise");
        // the landing lies where the first run ends, the second begins there, and both are
        // as steep
        assert!((at - first).abs() < 1e-9 && (base - first).abs() < 1e-9 && (first + second - 2.8).abs() < 1e-9);
        assert!((first / a - second / b).abs() < 1e-9);
    }

    #[test]
    fn a_ramp_that_turns_back_has_one_landing_over_both_turns() {
        let p = DVec2::new;
        // out, 1.4 m sideways, and back: the short stretch holds no run
        let parts = ramp_parts(&[p(0.0, 0.0), p(8.0, 0.0), p(8.0, 1.4), p(0.0, 1.4)], 1.2, 3.0).unwrap();
        assert_eq!(parts.len(), 3, "{parts:?}");
        let RampPart::Landing { outline, at } = &parts[1] else { panic!("{parts:?}") };
        assert!((at - 1.5).abs() < 1e-9, "half way up");
        // from the end of the runs (x = 7.4) to past the turn (x = 8.6), over both runs
        assert!((area(outline) - 1.2 * 2.6).abs() < 1e-9, "{outline:?}");
        assert!(ramp_parts(&[p(0.0, 0.0), p(0.01, 0.0)], 1.2, 3.0).is_none());
    }
}
