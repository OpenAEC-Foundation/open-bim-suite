//! The reinforcement tools of the Modeller: reinforcement drawn with clicks in the model.
//!
//! - **Reinforcement**: a click on a beam, a column, a slab or a wall gives it its usual
//!   reinforcement (a member its bars and stirrups, a slab or a wall its nets).
//! - **Stirrups**: two clicks on a reinforced beam or column give a stretch of it stirrups of
//!   its own, which stand there instead of its usual ones (closer together near a support).
//! - **Extra bars**: two clicks on a beam or a column give a stretch of it more bars along it;
//!   two clicks on a slab draw a line in plan with straight bars square to it.
//! - **Hairpins**: two clicks on a slab draw a line in plan with hairpins along it (a slab's
//!   edge), their legs towards the slab's inside.
//!
//! The first click picks the element (one without reinforcement gets its usual one first) and
//! is where the stretch or the line starts; the second is where it ends. On a member the place
//! clicked is the point of its axis nearest the cursor, rounded to 10 mm; on a slab the point
//! of its top under the cursor, snapped as other clicks are. The tool stays on; Esc drops the
//! first click, then lets the tool go. What is drawn is an extra of the element
//! (`bim_core::reinforcement::Extra`): its sizes are changed in the properties.

use crate::ext::modeller::*;
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::reinforcement::{Extra, LineForm};
use bim_core::{PlanarDef, Shape};
use glam::{DVec2, DVec3, Vec3};

/// Places along a member are rounded to this (metres).
const ROUND: f64 = 0.01;
/// What the tools draw until its sizes are typed (metres): stirrups this far apart, this many
/// bars along a member, and along a line in a slab hairpins and straight bars of these
/// diameters, spacing and lengths.
const STIRRUPS: f64 = 0.1;
const BARS: u32 = 2;
const HAIRPIN: (f64, f64, f64) = (0.008, 0.15, 0.6);
const STRAIGHT: (f64, f64, f64) = (0.012, 0.15, 2.0);

pub use crate::app::kinds::modeller::rebar::RebarTool;

/// How far along the line from `start` to `end` its point nearest the ray from `a` along `d`
/// lies (metres from `start`, within the line). `None` where the ray runs along the line.
fn along_axis(start: DVec3, end: DVec3, a: DVec3, d: DVec3) -> Option<f64> {
    let length = start.distance(end);
    let (u, v) = ((end - start).try_normalize()?, d.try_normalize()?);
    let w = start - a;
    let (b, e, f) = (u.dot(v), u.dot(w), v.dot(w));
    let across = 1.0 - b * b;
    (across > 1e-9).then(|| ((b * f - e) / across).clamp(0.0, length))
}

#[easy_ext::ext(RebarExt)]
pub impl App {
    /// Switches reinforcement tool `tool` on, or off when it is on; every other tool goes off.
    fn toggle_rebar_tool(&mut self, tool: RebarTool) {
        let on = self.modeller.rebar_tool != Some(tool);
        self.select_tool();
        self.modeller.rebar_tool = on.then_some(tool);
        self.modeller.refusal = None;
    }

    /// Esc while a reinforcement tool is on: drop the first click, else switch the tool off.
    fn escape_rebar_tool(&mut self) {
        self.modeller.refusal = None;
        self.modeller.rebar_at = None;
        if self.modeller.rebar_on.take().is_none() {
            self.modeller.rebar_tool = None;
        }
        self.modeller.points.clear();
    }

    /// Where a click at (x, y) lies on the selected element for a stretch or a line: on a
    /// member, how far along its axis (in `x`); on a slab, the point of its top in plan.
    fn rebar_place(&self, x: f32, y: f32, width: f32, height: f32) -> Option<DVec3> {
        let e = self.defined()?;
        match e.shape_in_project(&self.modeller.model.grid) {
            Shape::Linear(l) => {
                let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
                let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
                let a = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
                let d = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - a;
                let s = along_axis(l.start, l.end, a, d)?;
                Some(DVec3::new((s / ROUND).round() * ROUND, 0.0, 0.0))
            }
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { top, .. }, .. }) => {
                let p = self.plane_point(x, y, width, height, top)?;
                Some(self.snapped(p, x, y, width, height))
            }
            _ => None,
        }
    }

    /// A click of a reinforcement tool selected an element. The Reinforcement tool gives it its
    /// usual reinforcement. Another starts its stretch or its line there, on an element it can
    /// draw in (one without reinforcement gets its usual one first).
    fn rebar_first(&mut self, tool: RebarTool, x: f32, y: f32, width: f32, height: f32) {
        self.modeller.points.clear();
        self.modeller.rebar_on = None;
        self.modeller.rebar_at = None;
        if tool == RebarTool::Usual {
            return self.reinforce_clicked();
        }
        self.modeller.refusal = None;
        let Some(e) = self.defined() else { return };
        let takes = match (&e.shape, tool) {
            (Shape::Linear(_), RebarTool::Stirrups | RebarTool::Bars) => true,
            (Shape::Planar(PlanarDef { form: PlanarForm::Slab { slope: None, .. }, .. }), RebarTool::Bars | RebarTool::Hairpins) => true,
            _ => false,
        };
        if !takes {
            return;
        }
        let id = e.id;
        if e.reinforcement.is_none() && e.nets.is_none() {
            self.reinforce(true);
            if self.modeller.refusal.is_some() {
                return;
            }
            self.select_modelled(id);
        }
        if let Some(p) = self.rebar_place(x, y, width, height) {
            self.modeller.points.push(p);
            self.modeller.rebar_on = Some(id);
        }
    }

    /// The second click of a reinforcement tool: the stretch or the line ends there, and the
    /// element it started on gets it as an extra, with the tool's usual sizes. One the element
    /// cannot be made with is refused and told. The tool stays on for the next.
    fn rebar_second(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (Some(id), Some(tool), Some(&first)) = (self.modeller.rebar_on.take(), self.modeller.rebar_tool, self.modeller.points.first()) else { return };
        self.modeller.points.clear();
        self.modeller.rebar_at = None;
        self.select_modelled(id);
        let (Some(e), Some(second)) = (self.defined().cloned(), self.rebar_place(x, y, width, height)) else { return };
        let Some(extra) = self.rebar_extra(&e, tool, first, second) else { return };
        let mut extras = e.extras.clone();
        extras.push(extra);
        self.change_extras(&e, extras);
        self.select_modelled(id);
    }
    /// What tool `tool` draws on `e` from place `first` to place `second` (see `rebar_place`),
    /// with the tool's usual sizes; `None` where it draws nothing on such an element.
    fn rebar_extra(&self, e: &bim_core::Element, tool: RebarTool, first: DVec3, second: DVec3) -> Option<Extra> {
        Some(match (e.shape_in_project(&self.modeller.model.grid), tool, e.reinforcement, e.nets) {
            (Shape::Linear(_), RebarTool::Stirrups, Some(r), _) => Extra::Stirrups { from: first.x.min(second.x), to: first.x.max(second.x), diameter: r.stirrup, spacing: STIRRUPS, sort: None },
            (Shape::Linear(_), RebarTool::Bars, Some(r), _) => Extra::Bars { from: first.x.min(second.x), to: first.x.max(second.x), count: BARS, diameter: r.bottom.diameter.max(r.stirrup), top: false, sort: None },
            (Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }), RebarTool::Bars | RebarTool::Hairpins, _, Some(_)) if outline.len() > 1 => {
                // in the slab's own frame: from its first corner, along its first edge
                let along = (outline[1] - outline[0]).normalize_or_zero();
                let own = |p: DVec3| DVec2::new((p.truncate() - outline[0]).dot(along), (p.truncate() - outline[0]).dot(along.perp()));
                let (diameter, spacing, length, form) = if tool == RebarTool::Hairpins { (HAIRPIN.0, HAIRPIN.1, HAIRPIN.2, LineForm::Hairpin) } else { (STRAIGHT.0, STRAIGHT.1, STRAIGHT.2, LineForm::Top) };
                Extra::Line { a: own(first), b: own(second), diameter, spacing, length, form, sort: None }
            }
            _ => return None,
        })
    }

    /// The cursor rests at (x, y) after the first click of a reinforcement tool: the preview
    /// runs to there. False when no stretch or line is under way.
    fn rebar_hover(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if self.modeller.rebar_on.is_none() {
            return false;
        }
        self.modeller.rebar_at = self.rebar_place(x, y, width.max(1.0), height.max(1.0));
        true
    }

    /// The preview of the stretch or the line under way, over the viewport: from the first
    /// click to the cursor, the stirrups, bars or hairpins a click there would give, as lines,
    /// and beside the cursor how many and what. An end the kernel refuses (a line of no length,
    /// bars that lie outside the slab) shows the two points only.
    fn rebar_overlay(&self, ink: iced::Color) -> Option<crate::placing::PlacingOverlay> {
        let (id, tool, first, second) = (self.modeller.rebar_on?, self.modeller.rebar_tool?, *self.modeller.points.first()?, self.modeller.rebar_at?);
        let e = self.defined().filter(|e| e.id == id)?;
        let shape = e.shape_in_project(&self.modeller.model.grid);
        let mm = |v: f64| (v * 1000.0).round();
        let mut lines: Vec<[DVec3; 2]> = Vec::new();
        let mut rings: Vec<Vec<DVec3>> = Vec::new();
        let mut readout = None;
        let (mut from, mut to) = (first, second);
        let extra = self.rebar_extra(e, tool, first, second);
        match (&shape, e.reinforcement, e.nets, extra) {
            (Shape::Linear(l), Some(r), _, Some(extra)) => {
                let (axes, length) = bim_core::element::linear_axes(l).ok()?;
                (from, to) = (axes.origin + axes.z * first.x, axes.origin + axes.z * second.x);
                if let Ok(profile) = l.profile.profile() {
                    let outer = profile.outer();
                    let lo = outer.iter().fold(DVec2::splat(f64::INFINITY), |a, p| a.min(*p));
                    let hi = outer.iter().fold(DVec2::splat(f64::NEG_INFINITY), |a, p| a.max(*p));
                    let (lo, hi) = (lo + DVec2::splat(r.cover), hi - DVec2::splat(r.cover));
                    let extras = [extra];
                    let stirrups: Vec<_> = r.stirrups_in(length, &extras).into_iter().filter(|s| s.2.is_some()).collect();
                    for (s, _, _) in &stirrups {
                        rings.push([lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)].iter().map(|c| axes.point(*c) + axes.z * *s).collect());
                    }
                    let bars = r.extra_bars(&profile, length, &extras);
                    lines.extend(bars.iter().map(|(_, c, _, start, end)| [axes.point(*c) + axes.z * *start, axes.point(*c) + axes.z * *end]));
                    let stretch = format!("x = {}-{}", mm(first.x.min(second.x)), mm(first.x.max(second.x)));
                    readout = match extras[0] {
                        Extra::Stirrups { diameter, spacing, .. } => Some(format!("{} × Ø{}-{} · {stretch}", stirrups.len(), mm(diameter), mm(spacing))),
                        Extra::Bars { count, diameter, .. } => Some(format!("{count}Ø{} · {stretch}", mm(diameter))),
                        Extra::Line { .. } | Extra::Starters { .. } | Extra::HeadHairpins { .. } => None,
                    };
                }
            }
            (Shape::Planar(def @ PlanarDef { form: PlanarForm::Slab { top, .. }, .. }), _, Some(nets), Some(extra)) => {
                lines.push([first, second]);
                if let Ok(bars) = nets.laid(def, &self.modeller.model.openings_of(id), &[extra]) {
                    let bars: Vec<_> = bars.into_iter().filter(|b| b.extra.is_some()).collect();
                    for b in &bars {
                        let at = |p: DVec2, depth: f64| p.extend(top - depth);
                        lines.push([at(b.a, b.depth), at(b.b, b.depth)]);
                        if b.drop > 0.0 {
                            lines.push([at(b.a, b.depth + b.drop), at(b.b, b.depth + b.drop)]);
                            lines.push([at(b.a, b.depth), at(b.a, b.depth + b.drop)]);
                        }
                    }
                    if let Extra::Line { diameter, spacing, .. } = extra {
                        readout = Some(format!("{} × Ø{}-{} · {} mm", bars.len(), mm(diameter), mm(spacing), mm(first.distance(second))));
                    }
                }
            }
            _ => {}
        }
        let faces = rings.into_iter().chain(lines.into_iter().map(|l| l.to_vec())).map(|ring| vec![ring.into_iter().map(|p| p.as_vec3()).collect()]).collect();
        Some(crate::placing::PlacingOverlay { faces, points: vec![from.as_vec3()], cursor: to.as_vec3(), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, mark: None, readout })
    }
    /// The signs of the reinforcement the section along `from` → `to` cuts, in the section's
    /// own coordinates (along the line, up): of every reinforced element the upright plane goes
    /// through, a bar that crosses the plane a ring as thick as it is, and a bar or a side of a
    /// stirrup beyond the plane, no further than `depth`, a line. So a beam cut across shows
    /// its bars as dots in a stirrup, and a slab its bars along the cut as lines with those
    /// across as dots. Elements the plane does not go through show none: their bars lie in
    /// their concrete.
    fn rebar_signs_impl(&self, from: [f64; 2], to: [f64; 2], depth: f64, without: &std::collections::HashSet<u64>) -> Vec<crate::drawing::Segment> {
        let (from, to) = (DVec2::from(from), DVec2::from(to));
        let run = from.distance(to);
        let Some(way) = (to - from).try_normalize() else { return Vec::new() };
        // along the line, up, and how far beyond the plane
        let seen = |p: DVec3| DVec3::new((p.truncate() - from).dot(way), p.z, (p.truncate() - from).dot(way.perp()));
        let model = &self.modeller.model;
        let mut signs = Vec::new();
        for e in model.iter().filter(|e| !without.contains(&e.id.0)) {
            let lines = bar_lines(model, e);
            if lines.is_empty() {
                continue;
            }
            let lines: Vec<(DVec3, DVec3, f64, bool)> = lines.iter().map(|l| (seen(l.a), seen(l.b), l.diameter, l.stirrup)).collect();
            // the plane goes through it, within the line's ends
            let ends = lines.iter().flat_map(|l| [l.0, l.1]);
            let (near, far) = ends.clone().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.z), hi.max(p.z)));
            let (left, right) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
            if near >= 0.0 || far <= 0.0 || right <= 0.0 || left >= run {
                continue;
            }
            let flat = |p: DVec3| [p.x as f32, p.y as f32];
            for (a, b, diameter, stirrup) in lines {
                if (a.z < 0.0) != (b.z < 0.0) {
                    // it crosses the plane: a ring there (a stirrup's sides that do are left out)
                    let at = a + (b - a) * (a.z / (a.z - b.z));
                    if stirrup || at.x < 0.0 || at.x > run {
                        continue;
                    }
                    let corner = |i: usize| {
                        let turn = std::f64::consts::TAU * i as f64 / 8.0;
                        flat(at + DVec3::new(turn.cos(), turn.sin(), 0.0) * diameter / 2.0)
                    };
                    signs.extend((0..8).map(|i| [corner(i), corner(i + 1)]));
                } else if a.z >= 0.0 && a.z.max(b.z) <= depth {
                    // beyond the plane: its line, between the ends of the section's line
                    let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
                    if b.x - a.x < 1e-9 {
                        if a.x >= 0.0 && a.x <= run && a.distance(b) > 1e-6 {
                            signs.push([flat(a), flat(b)]);
                        }
                        continue;
                    }
                    let (lo, hi) = (a.x.max(0.0), b.x.min(run));
                    if hi > lo {
                        let on = |x: f64| a + (b - a) * ((x - a.x) / (b.x - a.x));
                        signs.push([flat(on(lo)), flat(on(hi))]);
                    }
                }
            }
        }
        signs
    }

    /// The centre lines of the bars in every reinforced element of the model, by the element.
    fn rebar_lines_impl(&self) -> Vec<(u64, [DVec3; 2])> {
        let model = &self.modeller.model;
        model.iter().flat_map(|e| bar_lines(model, e).into_iter().map(|l| (e.id.0, [l.a, l.b]))).collect()
    }
}

/// The centre lines of the bars in `e`, in the project's frame: a member's bars and stirrups, or
/// the nets of a slab or a wall with its starter bars and hairpins. None when it has none, or
/// when they do not fit.
fn bar_lines(model: &bim_core::Model, e: &bim_core::Element) -> Vec<bim_core::reinforcement::BarLine> {
    let mut lines = upright_lines(model, e);
    if let Some(tilt) = e.tilt {
        for l in &mut lines {
            (l.a, l.b) = (tilt.point(l.a), tilt.point(l.b));
        }
    }
    lines
}

/// The centre lines before the tilt of `e`.
fn upright_lines(model: &bim_core::Model, e: &bim_core::Element) -> Vec<bim_core::reinforcement::BarLine> {
    match (e.shape_in_project(&model.grid), e.reinforcement, e.nets) {
        (Shape::Linear(l), Some(r), _) => r.lines(&l, &e.extras).unwrap_or_default(),
        (Shape::Planar(p), _, Some(n)) => {
            let openings = model.openings_of(e.id);
            let mut lines = n.lines(&p, &openings, &e.extras).unwrap_or_default();
            lines.extend(n.bent_lines(&p, &openings, &e.extras, model.footing_of(e).as_ref()).unwrap_or_default());
            lines
        }
        _ => Vec::new(),
    }
}
