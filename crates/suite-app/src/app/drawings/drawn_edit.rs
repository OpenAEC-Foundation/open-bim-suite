//! The Edit tools of the Draw tab, on the line or shape picked on a floor plan: Explode makes a
//! shape loose lines again, and Offset leaves a copy of it a typed distance to the side clicked
//! (`docs/superpowers/specs/2026-11-18-modeller-draw-tab-design.md`).

use crate::app::marks::MarkPick;
use crate::app::App;
use openaec_ui::Language;

/// The Edit tools of two clicks: a first line, then the one it works on (or with).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PairKind {
    /// The second line loses its part on the side clicked, up to the first.
    Trim,
    /// The second line reaches on to the first.
    Extend,
    /// The two lines meet in an arc of the radius typed (none: in a corner).
    Fillet,
    /// The two lines meet in a bevel, the distance typed back along each.
    Chamfer,
    /// One click: the line gets longer at the end clicked, by the distance typed.
    Lengthen,
    /// The line loses the part between the two points clicked on it.
    Break,
}

impl PairKind {
    pub const ALL: [PairKind; 6] = [PairKind::Trim, PairKind::Extend, PairKind::Fillet, PairKind::Chamfer, PairKind::Lengthen, PairKind::Break];

    pub fn id(self) -> &'static str {
        match self {
            PairKind::Trim => "edit.trim",
            PairKind::Extend => "edit.extend",
            PairKind::Fillet => "edit.fillet",
            PairKind::Chamfer => "edit.chamfer",
            PairKind::Lengthen => "edit.lengthen",
            PairKind::Break => "edit.break",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            PairKind::Trim => "transform.trim",
            PairKind::Extend => "transform.extend",
            PairKind::Fillet => "transform.fillet",
            PairKind::Chamfer => "transform.chamfer",
            PairKind::Lengthen => "transform.extend",
            PairKind::Break => "edit.cut",
        }
    }

    pub fn label(self, l: Language) -> &'static str {
        match self {
            PairKind::Trim => l.text("Trimmen", "Trim"),
            PairKind::Extend => l.text("Verlengen", "Extend"),
            PairKind::Fillet => l.text("Afronden", "Fillet"),
            PairKind::Chamfer => l.text("Afschuinen", "Chamfer"),
            PairKind::Lengthen => l.text("Langer maken", "Lengthen"),
            PairKind::Break => l.text("Onderbreken", "Break"),
        }
    }

    /// Whether a size is typed for it: a fillet's radius, a chamfer's distance, how much longer.
    pub fn sized(self) -> bool {
        matches!(self, PairKind::Fillet | PairKind::Chamfer | PairKind::Lengthen)
    }

    /// What to click next: the first line, or the second.
    pub fn hint(self, l: Language, first: bool) -> &'static str {
        match (self, first) {
            (PairKind::Trim, true) => l.text("Klik de lijn waartegen getrimd wordt, of een wand of balk aan de kant die blijft · Esc: stoppen", "Click the line to trim against, or a wall or beam on the side that stays · Esc: stop"),
            (PairKind::Trim, false) => l.text("Klik het deel van een lijn dat weg moet · Esc: opnieuw", "Click the part of a line that goes · Esc: start again"),
            (PairKind::Extend, true) => l.text("Klik de lijn waar naartoe verlengd wordt · Esc: stoppen", "Click the line to extend to · Esc: stop"),
            (PairKind::Extend, false) => l.text("Klik de lijn die verlengd wordt · Esc: opnieuw", "Click the line that is extended · Esc: start again"),
            (PairKind::Lengthen, _) => l.text("Klik een lijn bij het eind dat langer wordt; een maat met een min maakt hem korter · Esc: stoppen", "Click a line near the end that gets longer; a distance with a minus makes it shorter · Esc: stop"),
            (PairKind::Break, true) => l.text("Klik een lijn waar de onderbreking begint · Esc: stoppen", "Click a line where the gap starts · Esc: stop"),
            (PairKind::Break, false) => l.text("Klik op dezelfde lijn waar de onderbreking eindigt · Esc: opnieuw", "Click the same line where the gap ends · Esc: start again"),
            (_, true) => l.text("Klik de eerste lijn, aan de kant die blijft · Esc: stoppen", "Click the first line, on the side that stays · Esc: stop"),
            (_, false) => l.text("Klik de tweede lijn, aan de kant die blijft · Esc: opnieuw", "Click the second line, on the side that stays · Esc: start again"),
        }
    }
}

/// A tool of two clicks under way: the first line clicked and where, and the size typed (mm).
#[derive(Debug, Clone, PartialEq)]
pub struct PairEdit {
    pub kind: PairKind,
    pub first: Option<(usize, [f64; 2])>,
    /// The wall or member clicked first in place of a line, and where.
    pub element: Option<(bim_core::ElementId, [f64; 2])>,
    pub size: String,
}

/// Where the endless lines through `a` and `b` cross; none for parallel ones.
pub fn crossing(a: &[[f64; 2]; 2], b: &[[f64; 2]; 2]) -> Option<[f64; 2]> {
    let (r, s) = ([a[1][0] - a[0][0], a[1][1] - a[0][1]], [b[1][0] - b[0][0], b[1][1] - b[0][1]]);
    let cross = r[0] * s[1] - r[1] * s[0];
    if cross.abs() <= 1e-12 * (r[0].hypot(r[1]) * s[0].hypot(s[1])).max(1e-12) {
        return None;
    }
    let t = ((b[0][0] - a[0][0]) * s[1] - (b[0][1] - a[0][1]) * s[0]) / cross;
    Some([a[0][0] + r[0] * t, a[0][1] + r[1] * t])
}

/// The two lines as a tool of two clicks leaves them (none: as it was), and the lines it adds.
pub type PairResult = ([Option<[[f64; 2]; 2]>; 2], Vec<[[f64; 2]; 2]>);

/// What a tool of two clicks makes of line `a` (clicked at `pa`) and line `b` (clicked at `pb`):
/// the two lines as they become, and the lines it adds between them (the arc of a fillet, the
/// bevel of a chamfer). None when the lines do not cross or the size does not fit.
pub fn pair_edit(kind: PairKind, a: [[f64; 2]; 2], pa: [f64; 2], b: [[f64; 2]; 2], pb: [f64; 2], size: f64) -> Option<PairResult> {
    let x = crossing(&a, &b)?;
    let dist = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
    // the end of a line on the side of a click, seen from the crossing
    let side = |line: &[[f64; 2]; 2], click: [f64; 2]| {
        let dot = |e: [f64; 2]| (click[0] - x[0]) * (e[0] - x[0]) + (click[1] - x[1]) * (e[1] - x[1]);
        if dot(line[0]) >= dot(line[1]) { 0 } else { 1 }
    };
    match kind {
        PairKind::Extend => {
            // the end nearest to the crossing goes there
            let end = if dist(b[0], x) <= dist(b[1], x) { 0 } else { 1 };
            let mut line = b;
            line[end] = x;
            (line[0] != line[1]).then_some(([None, Some(line)], Vec::new()))
        }
        PairKind::Trim => {
            // the crossing must be on the line trimmed; the end on the side clicked goes there
            let along = ((x[0] - b[0][0]) * (b[1][0] - b[0][0]) + (x[1] - b[0][1]) * (b[1][1] - b[0][1])) / dist(b[0], b[1]).powi(2).max(1e-18);
            if !(1e-9..=1.0 - 1e-9).contains(&along) {
                return None;
            }
            let mut line = b;
            line[side(&b, pb)] = x;
            Some(([None, Some(line)], Vec::new()))
        }
        PairKind::Fillet | PairKind::Chamfer => {
            // of each line the end on the side clicked stays; the other comes to the corner
            let (ka, kb) = (a[side(&a, pa)], b[side(&b, pb)]);
            let (la, lb) = (dist(ka, x), dist(kb, x));
            if la < 1e-9 || lb < 1e-9 {
                return None;
            }
            let (ua, ub) = ([(ka[0] - x[0]) / la, (ka[1] - x[1]) / la], [(kb[0] - x[0]) / lb, (kb[1] - x[1]) / lb]);
            if size <= 0.0 {
                return Some(([Some([ka, x]), Some([kb, x])], Vec::new()));
            }
            let half = (ua[0] * ub[0] + ua[1] * ub[1]).clamp(-1.0, 1.0).acos() / 2.0;
            // how far back from the corner each line ends
            let back = if kind == PairKind::Fillet { size / half.tan() } else { size };
            if !back.is_finite() || back >= la - 1e-9 || back >= lb - 1e-9 {
                return None;
            }
            let (ta, tb) = ([x[0] + ua[0] * back, x[1] + ua[1] * back], [x[0] + ub[0] * back, x[1] + ub[1] * back]);
            let between = if kind == PairKind::Chamfer {
                vec![[ta, tb]]
            } else {
                // the arc touches both lines: its middle is on the bisector, a radius short of its centre
                let (bx, by) = (ua[0] + ub[0], ua[1] + ub[1]);
                let run = bx.hypot(by).max(1e-12);
                let reach = size / half.sin() - size;
                crate::app::marks::DrawKind::Arc.shape_lines(&[ta, [x[0] + bx / run * reach, x[1] + by / run * reach], tb])
            };
            Some(([Some([ka, ta]), Some([kb, tb])], between))
        }
        // (of one line: see `Document::lengthen_view_line` and `Document::break_view_line`)
        PairKind::Lengthen | PairKind::Break => None,
    }
}

/// The distance Offset starts with (millimetres).
pub const OFFSET_DEFAULT: &str = "100";

/// The lines of a line or shape, `distance` to the side of `towards`: each corner where the
/// lines beside it meet again, so a rectangle stays a rectangle and a circle a circle. None for
/// no lines or no distance.
pub fn offset_lines(lines: &[[[f64; 2]; 2]], distance: f64, towards: [f64; 2]) -> Option<Vec<[[f64; 2]; 2]>> {
    if lines.is_empty() || !(distance.is_finite() && distance > 0.0) {
        return None;
    }
    let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9;
    // the left of each line, as a unit vector
    let normals: Vec<[f64; 2]> = lines
        .iter()
        .map(|l| {
            let (dx, dy) = (l[1][0] - l[0][0], l[1][1] - l[0][1]);
            let run = dx.hypot(dy).max(1e-12);
            [-dy / run, dx / run]
        })
        .collect();
    // the side clicked: that of the line nearest to the click
    let reach = |l: &[[f64; 2]; 2]| {
        let t = bim_core::predicates::along_segment(towards, l[0], l[1]);
        let at = [0, 1].map(|k| l[0][k] + (l[1][k] - l[0][k]) * t);
        ((towards[0] - at[0]).hypot(towards[1] - at[1]), at)
    };
    let (nearest, (_, at)) = lines.iter().map(reach).enumerate().min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))?;
    let side = (towards[0] - at[0]) * normals[nearest][0] + (towards[1] - at[1]) * normals[nearest][1];
    let d = if side >= 0.0 { distance } else { -distance };
    let n = lines.len();
    let closed = n > 1 && same(lines[n - 1][1], lines[0][0]);
    // a point shared by lines `a` and `b`, moved to where their offsets meet
    let corner = |p: [f64; 2], a: usize, b: usize| {
        let (na, nb) = (normals[a], normals[b]);
        let along = 1.0 + na[0] * nb[0] + na[1] * nb[1];
        if along < 1e-6 {
            // a line turning back on itself has no corner to meet in
            return [p[0] + na[0] * d, p[1] + na[1] * d];
        }
        [p[0] + (na[0] + nb[0]) * d / along, p[1] + (na[1] + nb[1]) * d / along]
    };
    let alone = |p: [f64; 2], k: usize| [p[0] + normals[k][0] * d, p[1] + normals[k][1] * d];
    Some(
        (0..n)
            .map(|k| {
                let before = if k > 0 && same(lines[k - 1][1], lines[k][0]) { Some(k - 1) } else if k == 0 && closed { Some(n - 1) } else { None };
                let after = if k + 1 < n && same(lines[k][1], lines[k + 1][0]) { Some(k + 1) } else if k + 1 == n && closed { Some(0) } else { None };
                [before.map_or_else(|| alone(lines[k][0], k), |j| corner(lines[k][0], j, k)), after.map_or_else(|| alone(lines[k][1], k), |j| corner(lines[k][1], k, j))]
            })
            .collect(),
    )
}

impl App {
    /// Makes the shape picked on the floor plan shown loose lines again; the line clicked stays
    /// picked. False when no shape is picked.
    pub fn explode_drawn(&mut self) -> bool {
        let Some((view, run)) = self.drawn_picked() else { return false };
        self.document.explode_view_shape(&view, run.start)
    }

    /// Makes one line, or one polyline, of the lines drawn on the view shown that are picked. False
    /// when they do not meet.
    pub fn join_drawn(&mut self) -> bool {
        let (Some(view), [first, others @ ..]) = (self.shown_view().map(str::to_string), &self.lines_picked()[..]) else { return false };
        let joined = self.document.join_view_lines(&view, *first, others);
        if let Some(at) = joined {
            self.set_lines_picked(vec![at]);
        }
        joined.is_some()
    }

    /// Whether the picked thing on the floor plan is a shape (to explode).
    pub fn shape_picked(&self) -> bool {
        self.drawn_picked().is_some_and(|(view, run)| self.document.shape_of(&view, run.start).1.is_some())
    }

    /// The wall, system or lying member selected alone while a floor plan shows, which Offset
    /// takes when no drawn line is picked: the element and its line seen from above.
    pub fn run_picked(&self) -> Option<(bim_core::ElementId, [[f64; 2]; 2])> {
        use bim_core::{element::PlanarForm, PlanarDef, Shape};
        self.shown_view().filter(|v| self.document.plan(v).is_some())?;
        let [id] = self.selected_modelled()[..] else { return None };
        let line = match self.modeller.model.get(id)?.shape_in_project(&self.modeller.model.grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => [start, end],
            Shape::System(s) if !s.lies() => [s.start, s.end],
            Shape::Linear(l) => [l.start.truncate(), l.end.truncate()],
            _ => return None,
        };
        (line[0].distance(line[1]) > 1e-3).then(|| (id, line.map(|p| p.to_array())))
    }

    /// Offset on or off: on only with a line or shape, or a wall or a member, picked on a floor
    /// plan.
    pub fn toggle_offset(&mut self) {
        if self.modeller.offset.take().is_some() || self.drawn_picked().is_none() && self.run_picked().is_none() {
            return;
        }
        if self.modeller.tool.is_some() {
            self.set_model_tool(None);
        }
        self.modeller.transform = None;
        self.modeller.pair_edit = None;
        self.modeller.offset = Some(OFFSET_DEFAULT.to_string());
    }

    /// The distance typed for Offset, in metres: millimetres as typed, a comma or a point.
    pub fn offset_distance(&self) -> Option<f64> {
        crate::document::typed_number(self.modeller.offset.as_ref()?).filter(|mm| *mm > 0.0).map(|mm| mm / 1000.0)
    }

    /// A click while Offset is on: a copy of the picked line or shape on that side of it, at the
    /// distance typed. The copy is picked, so the next click offsets on from it.
    pub fn offset_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (z, ..) = self.work_plane();
        let (Some(p), Some(distance), Some((view, run))) = (self.plane_point(x, y, width, height, z), self.offset_distance(), self.drawn_picked()) else { return };
        let kind = self.document.shape_of(&view, run.start).1;
        let Some(lines) = offset_lines(&self.document.view_lines(&view)[run], distance, [p.x, p.y]) else { return };
        let first = self.document.view_lines(&view).len();
        let added = match kind {
            Some(kind) => self.document.add_view_shape(&view, kind, &lines),
            None => self.document.add_view_lines(&view, &lines),
        };
        if added > 0 {
            self.mark_pick = Some(MarkPick::Line(first));
        }
    }

    /// A tool of two clicks on or off (the same one again: off). It works on a floor plan.
    pub fn toggle_pair_edit(&mut self, kind: PairKind) {
        let same = self.modeller.pair_edit.as_ref().is_some_and(|e| e.kind == kind);
        self.modeller.pair_edit = None;
        if same || self.shown_view().is_none_or(|v| self.document.plan(v).is_none()) {
            return;
        }
        if self.modeller.tool.is_some() {
            self.set_model_tool(None);
        }
        self.modeller.transform = None;
        self.modeller.offset = None;
        self.draw_tool = None;
        self.modeller.pair_edit = Some(PairEdit { kind, first: None, element: None, size: if kind.sized() { OFFSET_DEFAULT.to_string() } else { String::new() } });
    }

    /// Esc: the first line clicked goes, else the tool. False when none was on.
    pub fn escape_pair_edit(&mut self) -> bool {
        match self.modeller.pair_edit.as_mut() {
            Some(e) if e.first.is_some() || e.element.is_some() => (e.first, e.element) = (None, None),
            Some(_) => self.modeller.pair_edit = None,
            None => return false,
        }
        true
    }

    /// A click while a tool of two clicks is on: the line of the plan under it is its first
    /// line, or its second, and then the tool does its work and waits for a next pair.
    pub fn pair_click(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (z, ..) = self.work_plane();
        let (Some(p), Some(aside)) = (self.plane_point(x, y, width, height, z), self.plane_point(x + 8.0, y, width, height, z)) else { return };
        let Some(view) = self.shown_view().filter(|v| self.document.plan(v).is_some()).map(str::to_string) else { return };
        let (p, reach) = ([p.x, p.y], p.distance(aside));
        let Some(k) = self.drawn_line_at(p, reach) else { return };
        let Some(edit) = self.modeller.pair_edit.clone() else { return };
        self.pair_line(edit, &view, k, p);
    }

    /// The drawn line of the plan shown nearest to `p`, within `reach` of it.
    pub fn drawn_line_at(&self, p: [f64; 2], reach: f64) -> Option<usize> {
        let view = self.shown_view().filter(|v| self.document.plan(v).is_some())?;
        let away = |l: &[[f64; 2]; 2]| bim_core::predicates::to_segment(p, l[0], l[1]);
        self.document.view_lines(view).iter().map(away).enumerate().filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
    }

    /// Line `k` of `view`, clicked at `p`, is the first of a tool of two clicks, or its second.
    fn pair_line(&mut self, edit: PairEdit, view: &str, k: usize, p: [f64; 2]) {
        if edit.kind == PairKind::Lengthen {
            if crate::document::typed_number(&edit.size).is_some_and(|mm| self.document.lengthen_view_line(view, k, p, mm / 1000.0)) {
                self.mark_pick = Some(MarkPick::Line(k));
            }
            return;
        }
        if let (PairKind::Break, Some((first, at))) = (edit.kind, edit.first) {
            // (the click that ends the gap may be past the end of the line)
            let same = first == k || self.document.shape_of(view, first).0.contains(&k);
            if same && self.document.break_view_line(view, first, at, p) {
                self.mark_pick = None;
                if let Some(e) = self.modeller.pair_edit.as_mut() {
                    e.first = None;
                }
            }
            return;
        }
        let Some((first, at)) = edit.first.filter(|(first, _)| *first != k) else {
            if let Some(e) = self.modeller.pair_edit.as_mut() {
                e.first = Some((k, p));
            }
            self.mark_pick = Some(MarkPick::Line(k));
            return;
        };
        let size = crate::document::typed_number(&edit.size).filter(|mm| *mm >= 0.0).map_or(0.0, |mm| mm / 1000.0);
        let lines = self.document.view_lines(view);
        let Some((changed, between)) = pair_edit(edit.kind, lines[first], at, lines[k], p, size) else { return };
        // a line of a shape changed is a line of its own from here on
        for (index, line) in [first, k].into_iter().zip(changed) {
            if let Some(line) = line {
                while self.document.explode_view_shape(view, index) {}
                self.document.set_view_line(view, index, line);
            }
        }
        if between.len() > 1 {
            self.document.add_view_shape(view, crate::document::ShapeKind::Arc, &between);
        } else {
            self.document.add_view_lines(view, &between);
        }
        self.mark_pick = None;
        if let Some(e) = self.modeller.pair_edit.as_mut() {
            e.first = None;
        }
    }

    /// What a tool of two clicks waits for, in the banner.
    pub fn pair_hint(&self, l: Language) -> Option<String> {
        let e = self.modeller.pair_edit.as_ref()?;
        if e.element.is_some() {
            let next = if e.kind == PairKind::Trim {
                l.text("Klik de tweede wand of balk, aan de kant die blijft · Esc: opnieuw", "Click the second wall or beam, on the side that stays · Esc: start again")
            } else {
                l.text("Klik de wand of balk die verlengd wordt · Esc: opnieuw", "Click the wall or beam that is extended · Esc: start again")
            };
            return Some(format!("{}: {next}", e.kind.label(l)));
        }
        Some(format!("{}: {}", e.kind.label(l), e.kind.hint(l, e.first.is_none())))
    }

    /// What Offset waits for, in the banner.
    pub fn offset_hint(&self, l: Language) -> Option<String> {
        self.modeller.offset.as_ref()?;
        Some(format!("{}: {}", l.text("Offset", "Offset"), l.text("Klik aan de kant waar de kopie komt · Esc: stoppen", "Click on the side where the copy goes · Esc: stop")))
    }
}
