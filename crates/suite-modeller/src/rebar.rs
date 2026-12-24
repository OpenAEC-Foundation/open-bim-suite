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
//! - **Area reinforcement**: a click on a slab opens a sketch on it, the first corner of a
//!   rectangle there; what is drawn gets nets of its own (see `bar_areas`).
//! - **Cover**: a click on a face of a slab or a wall (its top, its underside, a side) gives
//!   that face the concrete cover chosen in the right pane; its nets lie inside it.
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
/// The cover the Cover tool gives until another is chosen, and those offered (millimetres).
const COVER: f64 = 35.0;
const COVERS: [u32; 8] = [20, 25, 30, 35, 40, 45, 50, 60];
const STRAIGHT: (f64, f64, f64) = (0.012, 0.15, 2.0);
/// The hairpins that tie a beam to the slab over it (metres): their diameter, how far apart they
/// stand at least, the length of their legs, how far they stay from the sides of the beam and
/// how far their tips stay under the cover of the slab (its nets lie there).
const TIE: Tie = Tie { diameter: 0.01, spacing: 0.5, leg: 0.45, side: 0.09, under: 0.025 };

struct Tie {
    diameter: f64,
    spacing: f64,
    leg: f64,
    side: f64,
    under: f64,
}

pub use crate::app::kinds::modeller::rebar::{AreaField, AreaMessage, RebarTool};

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

    /// The cover the Cover tool gives (metres); `None` when what is typed is none.
    fn cover_depth(&self) -> Option<f64> {
        let mm = match &self.modeller.cover_typed {
            Some(typed) => crate::element_props::number(typed.trim().trim_end_matches("mm"))?,
            None => COVER,
        };
        (mm > 0.0 && mm <= 500.0).then_some(mm / 1000.0)
    }

    /// A click of the Cover tool selected an element: the face of the slab or the wall under
    /// the cursor gets the cover chosen.
    fn cover_clicked(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.modeller.refusal = None;
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Planar(def) = e.shape_in_project(&self.modeller.model.grid) else { return };
        let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
        let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
        let from = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
        let way = inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - from;
        let Some(face) = bim_core::reinforcement::face_on_ray(&def, from, way) else { return };
        // an exposure class of the extension for the Netherlands: the cover it asks there
        let class = self.modeller.cover_class.clone().filter(|_| self.modeller.netherlands);
        let cover = match &class {
            Some(class) => crate::dutch_cover::DutchCoverExt::dutch_cover(self, &e, face, class).map(|a| a.nominal / 1000.0),
            None => self.cover_depth(),
        };
        let Some(cover) = cover else { return };
        self.change_cover(&e, |c| {
            c.set(face, cover);
            c.set_class(face, class.as_deref());
        });
    }

    /// The Cover tool's choice, for the right pane: the usual covers and one typed.
    fn cover_bar(&self, p: crate::theme::Palette, l: openaec_ui::Language) -> Option<iced::Element<'static, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{column, container, row, text, text_input};
        use openaec_ui::design::a11y::{self, action::button};
        if self.modeller.rebar_tool != Some(RebarTool::Cover) {
            return None;
        }
        let chosen = self.cover_depth().filter(|_| self.modeller.cover_class.is_none() || !self.modeller.netherlands).map(|v| (v * 1000.0).round() as u32);
        let choices = COVERS.chunks(4).fold(column![].spacing(4), |rows, four| {
            rows.push(four.iter().fold(row![].spacing(4), |line, mm| {
                let on = chosen == Some(*mm);
                line.push(button(text(mm.to_string()).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::CoverDepth(mm.to_string())))
            }))
        });
        let label = l.text("Dekking (mm)", "Cover (mm)");
        let typed = self.modeller.cover_typed.clone().unwrap_or_else(|| format!("{COVER:.0}"));
        let input = a11y::named(text_input("35", &typed).on_input(Message::CoverDepth).size(12).padding([5, 8]), a11y::Role::TextField, label);
        let mut rows = column![text(label).size(12).color(p.text_secondary), input, choices].spacing(6).push(crate::dutch_cover::DutchCoverExt::dutch_cover_bar(self, p, l));
        // the slab or the wall clicked: the covers it has now
        if let Some(e) = self.defined().filter(|e| matches!(e.shape, Shape::Planar(_))) {
            let has = crate::element_props::cover_text(&crate::element_props::shown_cover(e), [l.text("boven", "top"), l.text("onder", "bottom"), l.text("zijkant", "sides")]);
            rows = rows.push(text(format!("{}: {has}", e.name)).size(12));
        }
        if let Some(refusal) = &self.modeller.refusal {
            rows = rows.push(text(l.translate(refusal.reason())).size(12));
        }
        Some(container(rows).padding([2, 8]).into())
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
                // a point given in metres (see `place_model_point`) is taken as given
                if let Some(given) = self.modeller.exact.filter(|g| g.truncate().distance(p.truncate()) < 1e-3) {
                    return Some(given.truncate().extend(top));
                }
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
        if tool == RebarTool::Cover {
            return self.cover_clicked(x, y, width, height);
        }
        if tool == RebarTool::Area {
            // its first corner lies where the slab is clicked
            let slab = self.defined().filter(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }))).map(|e| e.id);
            let first = self.rebar_place(x, y, width, height).map(|p| p.truncate());
            if let Some(id) = slab {
                self.open_area_sketch(id, None, first);
            }
            return;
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
                    let extras = [extra];
                    let stirrups: Vec<_> = r.stirrups_in(length, &extras).into_iter().filter(|s| s.2.is_some()).collect();
                    for (s, _, _, ring) in r.stirrup_rings(&profile, length, &extras).into_iter().filter(|s| s.2.is_some()) {
                        rings.push(ring.iter().map(|c| axes.point(*c) + axes.z * s).collect());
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
                if let Ok(bars) = nets.laid(def, &self.modeller.model.openings_of(id), &[extra], &e.covers()) {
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
    /// The signs of the reinforcement the section along `plane` cuts, in the section's own
    /// coordinates (along the line, up): of every reinforced element the plane goes
    /// through, a bar that crosses the plane a circle as thick as it is, and a bar or a side of a
    /// stirrup beyond the plane, no further than `depth`, a line. So a beam cut across shows
    /// its bars as dots in a stirrup, and a slab its bars along the cut as lines with those
    /// across as dots. Elements the plane does not go through show none: their bars lie in
    /// their concrete.
    fn rebar_signs_impl(&self, plane: crate::document::CutPlane, without: &std::collections::HashSet<u64>) -> crate::drawing::Signs {
        let (run, depth) = (DVec2::from(plane.from).distance(DVec2::from(plane.to)), plane.depth);
        if run < 1e-9 {
            return Default::default();
        }
        // along the line, up (or across, of a level one), and how far beyond the plane
        let seen = |p: DVec3| DVec3::from(plane.seen(p.to_array()));
        let model = &self.modeller.model;
        let mut signs = crate::drawing::Signs::default();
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
                    // it crosses the plane: a circle there (a stirrup's sides that do are left out)
                    let at = a + (b - a) * (a.z / (a.z - b.z));
                    if stirrup || at.x < 0.0 || at.x > run {
                        continue;
                    }
                    signs.rounds.push(crate::drawing::Round { at: flat(at), radius: (diameter / 2.0) as f32 });
                } else if a.z >= 0.0 && a.z.max(b.z) <= depth {
                    // beyond the plane: its line, between the ends of the section's line
                    let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
                    if b.x - a.x < 1e-9 {
                        if a.x >= 0.0 && a.x <= run && a.distance(b) > 1e-6 {
                            signs.lines.push([flat(a), flat(b)]);
                            signs.thick.push(diameter as f32);
                        }
                        continue;
                    }
                    let (lo, hi) = (a.x.max(0.0), b.x.min(run));
                    if hi > lo {
                        let on = |x: f64| a + (b - a) * ((x - a.x) / (b.x - a.x));
                        signs.lines.push([flat(on(lo)), flat(on(hi))]);
                        signs.thick.push(diameter as f32);
                    }
                }
            }
        }
        signs
    }

    /// The hairpins between the selected level reinforced beams and the slab that lies on each,
    /// not yet in the model: evenly over the beam, square to it, their legs down in it. A beam
    /// without a slab on it gives none, nor does one that has them.
    fn slab_ties(&self) -> Vec<bim_core::Element> {
        use bim_core::{Element, LinearData, LinearDef, ProfileDef};
        let model = &self.modeller.model;
        let slabs: Vec<_> = model
            .iter()
            .filter_map(|e| match e.shape_in_project(&model.grid) {
                Shape::Planar(def) => match &def.form {
                    PlanarForm::Slab { outline, top, slope: None, .. } => Some((outline.clone(), *top, top - def.total_thickness(), e.covers().top)),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let pins: Vec<DVec3> = model
            .iter()
            .filter(|e| e.hairpin_leg().is_some())
            .filter_map(|e| match e.shape_in_project(&model.grid) {
                Shape::Linear(l) => Some((l.start + l.end) / 2.0),
                _ => None,
            })
            .collect();
        let mut ties = Vec::new();
        for e in self.selected_modelled().into_iter().filter_map(|id| model.get(id)).filter(|e| e.reinforcement.is_some()) {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { continue };
            let Ok(profile) = l.profile.profile() else { continue };
            let (lo, hi) = profile.outer().iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
            let (a, b) = (l.start.truncate(), l.end.truncate());
            let (Some(way), length, half) = ((b - a).try_normalize(), a.distance(b), (hi.x - lo.x) / 2.0 - TIE.side) else { continue };
            if (l.start.z - l.end.z).abs() > 1e-6 || l.roll.abs() > 1e-9 || half <= 0.0 {
                continue;
            }
            let head = l.start.z + hi.y;
            let on = |q: DVec2| slabs.iter().find(|(outline, top, foot, _)| head > foot - 0.005 && head < *top && bim_core::predicates::point_in_ring(q, outline) != bim_core::predicates::Inside::Outside);
            let count = (length / TIE.spacing).floor().max(1.0) as usize;
            let mut own = Vec::with_capacity(count);
            for k in 0..count {
                let at = a + way * (length * (k as f64 + 0.5) / count as f64);
                let Some((_, top, _, cover)) = on(at) else { continue };
                let (tip, side) = (top - cover - TIE.under, way.perp() * half);
                if pins.iter().any(|p| p.distance(at.extend(tip)) < 0.05) {
                    continue;
                }
                let shape = Shape::Linear(LinearDef { start: (at - side).extend(tip), end: (at + side).extend(tip), profile: ProfileDef::Circle { diameter: TIE.diameter }, roll: 0.0, role: Default::default() });
                let mut bar = Element::in_project(&model.grid, "Koppelhaarspeld", e.level.clone(), shape);
                bar.kind_data = LinearData::bar_of(Some(TIE.leg));
                own.push(bar);
            }
            ties.extend(own);
        }
        ties
    }

    /// Puts them in the model, all in one step; the beams stay selected.
    fn tie_to_slab(&mut self) {
        let (beams, ties) = (self.selected_modelled(), self.slab_ties());
        if ties.is_empty() {
            return;
        }
        self.modeller.refusal = None;
        match self.modeller.model.add_all(ties) {
            Ok(_) => {
                self.show_modelled();
                self.select_members(&beams);
                self.selection_changed();
            }
            Err((_, refusal)) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The bars in every reinforced element of the model by the element, or those of `of` alone.
    fn rebar_lines_impl(&self, of: Option<u64>) -> Vec<(u64, bim_core::reinforcement::BarLine)> {
        let model = &self.modeller.model;
        let own = |e: &bim_core::Element| bar_lines(model, e).into_iter().map(|l| (e.id.0, l)).collect::<Vec<_>>();
        match of {
            Some(id) => model.get(bim_core::ElementId(id)).map_or_else(Vec::new, own),
            None => model.iter().flat_map(own).collect(),
        }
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
    match (e.shape_in_project(&model.grid), e.reinforcement, e.plate_bars()) {
        (Shape::Linear(l), Some(r), _) => r.lines(&l, &e.extras, &model.tongues(e.id)).unwrap_or_default(),
        (Shape::Planar(p), _, Some(n)) => {
            let openings = model.openings_of(e.id);
            let mut lines = n.lines(&p, &openings).unwrap_or_default();
            lines.extend(n.bent_lines(&p, &openings, model.footing_of(e).as_ref()).unwrap_or_default());
            lines
        }
        _ => Vec::new(),
    }
}
