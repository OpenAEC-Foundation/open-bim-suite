//! Grips: a selected wall, curtain wall or linear element (a beam, a column, a run
//! of duct, pipe or cable tray: one element in every role) shows a small gizmo at each end of its axis
//! (see `crate::ends`) and a square in its middle, without edit mode. Dragging an end moves that end; dragging the middle moves
//! the whole element. A click on an end picks that end: G and MV move it, and a click beside it lets
//! it go. The move snaps and is rounded as in edit mode, X and Y hold it to an axis,
//! and Esc drops it.
//!
//! On a plan the ends of an upright pile or column lie on one spot: its grip and its arrows move
//! the whole of it there.
//!
//! When the middle is put down (the whole element moved), the walls and curtain walls joined to it
//! follow:
//! - an end that met a moved end (a corner) moves with it;
//! - an end that lay on the moved axis, between its ends (a T-junction), slides along its own line
//!   to where it meets the moved axis.
//!
//! An end dragged alone changes that element only. The kernel then cuts the corners again. If it refuses any of them, nothing moves and the
//! banner says why.

use crate::ext::modeller::*;
use crate::edit::{edit_points, with_points, Edit, EditOverlay};
use crate::app::App;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Shape};
use glam::{DVec2, DVec3};
use iced::Color;

/// Ends this close in plan meet (metres), as the kernel's wall corners take them.
const MEET: f64 = 1e-3;

/// How far either side of its axis an element with grips reaches: half a wall's thickness, half a
/// curtain wall's member. `None` for an element without grips (anything but those two).
pub(crate) fn half_width(shape: &Shape) -> Option<f64> {
    match shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { .. }, .. }) => Some(p.total_thickness() / 2.0),
        Shape::System(s) if !s.lies() => Some(s.member.max_element() / 2.0),
        _ => None,
    }
}

/// Whether a shape has grips: a wall, a curtain wall that stands, or a linear element in any role
/// (a beam, a column, a duct, a pipe, a cable tray); not a reinforcing bar, which has its own.
pub(crate) fn has_grips(e: &bim_core::Element) -> bool {
    // (a tilted one stands elsewhere than its definition says: no grips)
    e.tilt.is_none() && (half_width(&e.shape).is_some() || e.linear_kind().is_some_and(bim_core::LinearKind::has_grips))
}

/// Where the line through `a` and `b` meets the line through `c` and `d` (in plan), unless they
/// run (nearly) parallel.
pub fn crossing(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<DVec2> {
    let (r, s) = (b - a, d - c);
    let denom = r.perp_dot(s);
    if denom.abs() < 1e-9 * r.length() * s.length() {
        return None;
    }
    Some(a + r * ((c - a).perp_dot(s) / denom))
}

#[easy_ext::ext(GripsExt)]
pub impl App {
    /// The selected element with grips: one alone, outside edit mode and with no tool on.
    fn gripped(&self) -> Option<ElementId> {
        if self.modeller.edit.is_some() || self.modeller.sketch.is_some() || self.modeller.tool.is_some() || self.modeller.rebar_tool.is_some() || self.measure.tool.is_some() || self.plane_picking {
            return None;
        }
        let [id] = self.selected_modelled()[..] else { return None };
        (has_grips(self.modeller.model.get(id)?) || self.modeller.model.movable_node(id).is_some()).then_some(id)
    }

    /// The grips of the selected element over the viewport: its ends, then its middle. A wall of
    /// an opened file that the Modeller can take over has them too (see `take_over`).
    fn grip_overlay(&self, ink: Color, fill: Color) -> Option<EditOverlay> {
        // (while a move, a copy, a rotation or a mirror waits for its points the grips are away:
        // a click where one lies is a point of the command, not a grip taken)
        if self.copying() || self.modeller.transform.is_some() || !self.annotates { return None; }
        // area reinforcement picked: its outline and its bars, and no grips of its slab
        if self.picked_area().is_some() {
            return Some(EditOverlay { mesh: None, wall_edges: None, arc_grips: Vec::new(), arrows: Vec::new(), ways: Vec::new(), fading: Vec::new(), selected_sketch_line: None, picked: Vec::new(), points: Vec::new(), closed: false, lines: Some(self.area_lines()), view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink, fill });
        }
        // a grid line or a member of a curtain wall is picked: that is what is dragged
        if self.picked_curtain_part().is_some() {
            return None;
        }
        // a floor has grips of its own: its edges, its top and its underside
        if let Some(overlay) = self.slab_overlay(ink, fill) {
            return Some(overlay);
        }
        let shape = match self.gripped() {
            Some(id) => self.modeller.model.get(id)?.shape_in_project(&self.modeller.model.grid),
            None => self.source_gripped()?.shape,
        };
        if let Some(node)=self.gripped().and_then(|id|self.modeller.model.movable_node(id)) {
            return Some(EditOverlay { mesh:None, wall_edges:None, arc_grips: Vec::new(), arrows: Vec::new(), ways: Vec::new(), fading: Vec::new(), selected_sketch_line:None, picked:vec![false],
                points:vec![node.as_vec3()],closed:false,lines:Some(Vec::new()),
                view_proj:self.camera.view_proj(self.aspect())*self.model_matrix(),ink,fill });
        }
        let (mut points, _) = edit_points(&shape);
        // a modelled wall or system seen from aside: the middle at half its height, then the grips
        // of its top and its foot
        match self.gripped().and_then(|_| self.standing_grips(&shape)) {
            Some(standing) => points.extend(standing),
            None => points.push((points[0] + points[1]) / 2.0),
        }
        // only the axis is drawn: the grips of the middle, the top and the foot stand on their own
        let axis = vec![[points[0].as_vec3(), points[1].as_vec3()]];
        // its ends go the ways of their arrows; without those each is one arrow along the element
        let ways = self.end_ways(&shape, &points);
        let mut arrows = crate::shape_handles::arrows(&points);
        if !ways.is_empty() {
            arrows.retain(|(i, _)| *i > 1);
        }
        Some(EditOverlay {
            mesh: None,
            wall_edges: None, arc_grips: Vec::new(), arrows, ways, fading: Vec::new(),
            selected_sketch_line: None,
            picked: vec![false; points.len()],
            points: points.iter().map(|p| p.as_vec3()).collect(),
            closed: false,
            lines: Some(axis),
            view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(),
            ink,
            fill,
        })
    }

    /// A press on grip `index` of the selected element: an end, or (past them) the middle, which
    /// moves both.
    fn grip_press(&mut self, mut index: usize) {
        if self.gripped().is_none() {
            // a wall of an opened file: taken over first, then dragged as a modelled wall
            let Some(source) = self.source_gripped() else { return };
            let (shown, _) = edit_points(&source.shape);
            let Some(taken) = self.take_over(source) else { return };
            // taken over with its ends changed round, the grip pressed is its other end
            let ends = self.modeller.model.get(taken).map(|e| edit_points(&e.shape_in_project(&self.modeller.model.grid)).0);
            if index < 2 && ends.is_some_and(|e| e[0].distance(shown[0]) > e[0].distance(shown[1])) {
                index = 1 - index;
            }
        }
        let Some(element) = self.gripped() else { return };
        if index == crate::shape_handles::TOP_GRIP || index == crate::shape_handles::BASE_GRIP {
            return self.begin_stand_drag(element, index == crate::shape_handles::BASE_GRIP);
        }
        // a pile or a column on a plan: its ends lie on one spot, and what is pulled there is the whole
        if index < 2 && self.ends_on_one_spot(element) {
            index = 2;
        }
        // the middle grip seen from aside stands at half the height: the move is held there
        let shown = self.modeller.model.get(element).map(|e| e.shape_in_project(&self.modeller.model.grid)).and_then(|s| self.standing_grips(&s)).map(|g| g[0]);
        let picked = if index < 2 { vec![index] } else { vec![0, 1] };
        self.modeller.edit = Some(Edit { element, mesh: None, picked, grab: None, grips: true, ends: false });
        self.begin_grab(index, false);
        if let (false, Some(held), Some(grab)) = (index < 2, shown, self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut())) {
            grab.origin = held;
        }
    }

    /// Whether the drawing shown looks along linear element `id`, so that both its ends lie on one
    /// spot of it: an upright pile or column on a plan. (In 3D each end can be told apart.)
    fn ends_on_one_spot(&self, id: ElementId) -> bool {
        let Some(frame) = self.shown_view().and_then(|view| self.drawing_frame(view)) else { return false };
        let Some(Shape::Linear(l)) = self.modeller.model.get(id).map(|e| e.shape_in_project(&self.modeller.model.grid)) else { return false };
        let run = l.end - l.start;
        run.dot(frame.u.as_dvec3()).hypot(run.dot(frame.v.as_dvec3())) < MEET
    }

    /// Puts a grip's move down, the element's points now at `points`: it and the walls joined to
    /// it take their new places, if the kernel can make every one; else nothing moves.
    fn put_grip_down(&mut self, points: Vec<DVec3>, moved: bool) {
        let edited = self.edited().map(|(e, s)| (e.id, s));
        self.modeller.edit = None;
        let Some((id, shape)) = edited.filter(|_| moved) else { return };
        let (before, _) = edit_points(&shape);
        let mut changes = vec![(id, with_points(&shape, &points))];
        // a linear element has no walls to bring along: its fittings and runs follow as they do
        // after a typed change, by the joins
        let linear = matches!(shape, Shape::Linear(_));
        if linear {
            let grid=self.modeller.model.grid;
            let Some(old)=self.modeller.model.get(id) else{return};
            let changed=old.reshaped(&grid,changes.remove(0).1);
            match self.modeller.model.edit_connected(vec![changed],&[]) {
                Ok(ids)=>{self.modeller.refusal=None;self.joins_follow(&ids);self.show_modelled();self.select_modelled(id);}
                Err(r)=>self.modeller.refusal=Some(r),
            }
            return;
        }
        // only a drag of the middle (both ends by the same vector) takes the joined walls along; an
        // end dragged alone changes that element only, and the kernel recomputes the joins
        let whole = (0..2).all(|i| ((points[i] - before[i]) - (points[0] - before[0])).length() < 1e-9);
        if whole {
            changes.extend(self.followers(id, &shape, [before[0], before[1]], [points[0], points[1]]));
        }
        let kept = self.modeller.model.clone();
        let grid = self.modeller.model.grid;
        for (e, shape) in changes {
            let Some(old) = self.modeller.model.get(e) else { continue };
            let mut element = old.reshaped(&grid, shape);
            element.id = e;
            if let Err(refusal) = self.modeller.model.replace(element) {
                self.modeller.model = kept;
                self.modeller.refusal = Some(refusal);
                return;
            }
        }
        self.modeller.refusal = None;

        self.show_modelled();
        self.select_modelled(id);
    }

    /// The walls and curtain walls joined to element `id` (definition `shape`, its axis ends moved
    /// from `from` to `to`) with their ends moved to follow it, scene coordinates.
    fn followers(&self, id: ElementId, shape: &Shape, from: [DVec3; 2], to: [DVec3; 2]) -> Vec<(ElementId, Shape)> {
        let grid = self.modeller.model.grid;
        let half = half_width(shape).unwrap_or(0.0);
        let (a, b) = (from[0].truncate(), from[1].truncate());
        let length = a.distance(b);
        let mut out = Vec::new();
        for e in self.modeller.model.iter().filter(|e| e.id != id) {
            let theirs = e.shape_in_project(&grid);
            if half_width(&theirs).is_none() {
                continue;
            }
            let (mut ends, _) = edit_points(&theirs);
            let mut changed = false;
            for k in 0..2 {
                let q = ends[k].truncate();
                let moved_to = if let Some(i) = (0..2).find(|&i| q.distance(from[i].truncate()) <= MEET) {
                    // a corner: the end goes with the moved end
                    Some(to[i].truncate())
                } else {
                    // a T-junction: the end lies on the axis, away from its ends, within its half width
                    let t = (q - a).dot(b - a) / (length * length).max(1e-300);
                    let on = t * length > MEET && (1.0 - t) * length > MEET && (a + (b - a) * t).distance(q) <= half + MEET;
                    let other = ends[1 - k].truncate();
                    if on { crossing(other, q, to[0].truncate(), to[1].truncate()) } else { None }
                };
                if let Some(p) = moved_to.filter(|p| p.distance(q) > 1e-9) {
                    ends[k] = p.extend(ends[k].z);
                    changed = true;
                }
            }
            if changed {
                out.push((e.id, with_points(&theirs, &ends)));
            }
        }
        out
    }
}
