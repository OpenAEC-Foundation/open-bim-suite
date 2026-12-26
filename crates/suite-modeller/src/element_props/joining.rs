//! What an element is attached to and joined with: its top and base, openings and recesses, the
//! join of walls and members, and breaks.

use super::*;

#[easy_ext::ext(ElementJoinExt)]
pub impl App {
    /// The selected wall reaches up to the underside of the lowest roof or floor above it (raised
    /// to reach it where it was lower), or is let go of it; one step.
    fn attach_top(&mut self, on: bool) {
        let Some(mut e) = self.defined().cloned() else { return };
        if !on {
            if e.under.take().is_some() {
                self.change_element(e);
            }
            return;
        }
        let Some((above, needed)) = self.modeller.model.slab_above(&e) else { return };
        e.under = Some(above);
        if e.top.is_none() {
            if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) = &mut e.shape {
                *height = height.max(needed);
            }
        }
        self.change_element(e);
    }

    /// The selected wall stands on the highest floor or roof below it (made longer down to it where
    /// it stood over it), or is let go of it; one step.
    fn attach_base(&mut self, on: bool) {
        let Some(mut e) = self.defined().cloned() else { return };
        if !on {
            if e.on.take().is_some() {
                self.change_element(e);
            }
            return;
        }
        let Some((below, low)) = self.modeller.model.slab_below(&e) else { return };
        e.on = Some(below);
        if let Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, base, .. }, openings, .. }) = &mut e.shape {
            let down = *base - low;
            if down > 0.0 {
                (*base, *height) = (low, *height + down);
                // what is in it stays where it is
                openings.iter_mut().for_each(|o| o.sill += down);
            }
        }
        self.change_element(e);
    }

    /// Adds a door (with no sill) or a window in the middle of the selected wall or timber frame,
    /// if it fits.
    fn add_opening(&mut self, door: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Some((_, length)) = openings_of(&shape) else { return };
        let (width, height, sill) = if door { DOOR } else { WINDOW };
        if let Some(openings) = openings_mut(&mut shape) {
            openings.push(Opening { along: (length - width) / 2.0, sill, width, height, framing: None });
        }
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    /// Adds an opening to the selected floor (a lying system), in its middle: a rectangular one
    /// 600 square, or a round one of 200.
    /// Divides the bays of the selected system as `division` says.
    fn set_division(&mut self, division: bim_core::Division) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        s.division = Some(division);
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    fn add_recess(&mut self, round: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        if !s.lies() {
            return;
        }
        // in the middle of what it covers, measured from its line's start
        let Some(dir) = (s.end - s.start).try_normalize() else { return };
        let outline = crate::slab_handles::lying_outline(s).unwrap_or_default();
        let middle = outline.iter().fold(glam::DVec2::ZERO, |sum, p| sum + *p) / outline.len().max(1) as f64 - s.start;
        let (u, v) = (middle.dot(dir), middle.dot(dir.perp()));
        let size = if round { 0.2 } else { 0.6 };
        let framing = round.then(|| bim_core::OpeningFraming { round: true, ..Default::default() });
        s.openings.push(Opening { along: u - size / 2.0, sill: v - size / 2.0, width: size, height: size, framing });
        self.modeller.refusal = None;
        self.change_shape(&e, shape);
    }

    /// Gives the selected join another kind (a cut stays a cut). An end plate starts with its
    /// default sizes.
    fn set_join_kind(&mut self, kind: ConnectionKind) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        // (a bend of another make is the same kind of join, made otherwise)
        let other_make = match (&c.kind, &kind) {
            (ConnectionKind::Bend(now), ConnectionKind::Bend(to)) => now.make != to.make && now.radius == to.radius,
            (ConnectionKind::Transition(now), ConnectionKind::Transition(to)) => now.offset.is_some() && to.offset.is_some() && now.offset != to.offset,
            _ => false,
        };
        if c.kind == ConnectionKind::Cut || !other_make && std::mem::discriminant(&c.kind) == std::mem::discriminant(&kind) {
            return;
        }
        let mut changed = e.clone();
        // (the stiffness was that of the other kind)
        changed.shape = Shape::Connection(ConnectionDef { kind, stiffness: None, ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Gives the selected join the recipe of a type of the library, sizes and all (a cut stays a
    /// cut, and a join of members takes no cut). One with an edge finish is for a join of two
    /// planar elements, and only for that: it keeps the gap the join has unless it says one.
    fn set_join_recipe_impl(&mut self, kind: ConnectionKind, line: bim_core::LineJoin, stiffness: Option<f64>) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let planars = c.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.base() == bim_core::BaseKind::Planar));
        if c.kind == ConnectionKind::Cut || kind == ConnectionKind::Cut || planars != line.finish.is_some() {
            return;
        }
        let line = if planars { bim_core::LineJoin { finish: line.finish, bevel: line.bevel, gap: line.gap.or(c.line.gap), ..c.line } } else { c.line };
        // a cap stays on the end it is on, which its type does not say; no other join becomes one
        let kind = match (kind, c.kind) {
            (ConnectionKind::Cap(cap), ConnectionKind::Cap(on)) => ConnectionKind::Cap(bim_core::join::Cap { at_end: on.at_end, ..cap }),
            (ConnectionKind::Cap(_), _) | (_, ConnectionKind::Cap(_)) => return,
            // (nor does one of a bend say how it is made)
            (ConnectionKind::Bend(bend), ConnectionKind::Bend(now)) => ConnectionKind::Bend(bim_core::join::Bend { make: now.make, ..bend }),
            // (nor one of a tee how its branch leaves the run)
            (ConnectionKind::Tee(tee), ConnectionKind::Tee(now)) => ConnectionKind::Tee(bim_core::join::Tee { make: now.make, turned: now.turned, ..tee }),
            // (nor one of a transition that it lies between two lines)
            (ConnectionKind::Transition(made), ConnectionKind::Transition(now)) => ConnectionKind::Transition(bim_core::join::Transition { offset: now.offset, ..made }),
            (kind, _) => kind,
        };
        let made = ConnectionDef { kind, line, stiffness, ..c.clone() };
        if made == *c {
            return;
        }
        let mut changed = e.clone();
        changed.shape = Shape::Connection(made);
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// The selected elements with a body (not connections), in the order they were picked.
    fn selected_bodies_in_order(&self) -> Vec<bim_core::ElementId> {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() != bim_core::BaseKind::Connection)).collect()
    }

    /// Whether two walls or slabs are selected, or more with a slab among them, which a line join
    /// can join.
    fn selected_planars(&self) -> bool {
        let planar = |id: bim_core::ElementId| self.modeller.model.get(id).is_some_and(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. } | PlanarForm::Slab { .. }, .. })));
        let picked = self.selected_bodies_in_order();
        picked.len() >= 2 && picked.into_iter().all(planar) && !self.selected_wall_node()
    }

    /// Joins the wall and the slab, the two slabs (or walls), or the three or more of them,
    /// selected, as the model joins them unless told otherwise (a slab runs through over a wall,
    /// the thicker one of two slabs does). Those joined already take the join again. What cannot be joined (not touching) is
    /// refused.
    fn join_planes(&mut self, name: &str) {
        self.modeller.refusal = None;
        if !self.selected_planars() {
            self.modeller.refusal = Some(bim_core::Refusal::WallJoin);
            return;
        }
        let picked = self.selected_bodies_in_order();
        let made = match self.modeller.model.line_join_of(&picked) {
            Ok(made) => made,
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                return;
            }
        };
        self.put_join(name, made);
    }

    /// Whether three or more walls are selected, which can be joined where they meet.
    fn selected_wall_node(&self) -> bool {
        let wall = |id: bim_core::ElementId| self.modeller.model.get(id).is_some_and(|e| matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })));
        let picked = self.selected_bodies_in_order();
        picked.len() >= 3 && picked.into_iter().all(wall)
    }

    /// Joins the three or more walls selected in one connection: the one picked first runs
    /// through and the others stop at its face, or (`through` false) all are mitred to the
    /// centre. Walls that do not meet at one point are refused.
    fn join_walls(&mut self, through: bool, name: &str) {
        self.modeller.refusal = None;
        if !self.selected_wall_node() {
            self.modeller.refusal = Some(bim_core::Refusal::WallJoin);
            return;
        }
        let kind = if through { ConnectionKind::Butt } else { ConnectionKind::Mitre };
        let Some(made) = ConnectionDef::of(kind, &self.selected_bodies_in_order()) else { return };
        self.put_join(name, made);
    }

    /// Lets the selected end plate follow the profile it is bolted to (against the web of an
    /// I-section), or lie on its outermost face.
    fn set_join_on_web(&mut self, on: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let ConnectionKind::EndPlate(plate) = c.kind else { return };
        if plate.follows_profile == on {
            return;
        }
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { kind: ConnectionKind::EndPlate(bim_core::join::EndPlate { follows_profile: on, ..plate }), ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Lets member `id` of the selected join run through: it becomes its primary, the others
    /// keep their order.
    fn join_through(&mut self, id: bim_core::ElementId) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        if c.primary == id || !c.joins(id) {
            return;
        }
        let members: Vec<_> = std::iter::once(id).chain(c.members().filter(|m| *m != id)).collect();
        let Some(turned) = ConnectionDef::of(c.kind, &members) else { return };
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { line: c.line, stiffness: c.stiffness, ..turned });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Makes connection `made`, or gives the connection that joins the same members already its
    /// definition.
    fn put_join(&mut self, name: &str, made: ConnectionDef) {
        let same = |c: &ConnectionDef| {
            let mut a: Vec<_> = c.members().collect();
            let mut b: Vec<_> = made.members().collect();
            a.sort();
            b.sort();
            c.kind != ConnectionKind::Cut && a == b
        };
        let existing = self.modeller.model.iter().find(|e| matches!(&e.shape, Shape::Connection(c) if same(c))).cloned();
        if let Some(mut joined) = existing {
            let id = joined.id;
            joined.shape = Shape::Connection(made);
            match self.modeller.model.replace(joined) {
                Ok(()) => {
                    self.show_modelled();
                    self.select_modelled(id);
                }
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
            return;
        }
        let level = self.modeller.model.get(made.primary).and_then(|e| e.level.clone());
        // made, the join is the selection: its properties turn it or finish it
        match self.add_element(name, level, Shape::Connection(made)) {
            Ok(id) => self.select_modelled(id),
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Gives the selected join of planar elements another edge finish: square (the primary runs
    /// through), mitre or bevel. A join of parts left apart is made again for it.
    fn set_join_finish(&mut self, finish: bim_core::EdgeFinish) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        if c.kind == ConnectionKind::Cut || (c.kind != ConnectionKind::Apart && c.line.finish == Some(finish)) {
            return;
        }
        let kind = match (c.kind, finish) {
            (ConnectionKind::Apart, bim_core::EdgeFinish::Square) => ConnectionKind::Butt,
            (ConnectionKind::Apart, _) => ConnectionKind::Mitre,
            (kind, _) => kind,
        };
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { kind, line: bim_core::LineJoin { finish: Some(finish), ..c.line }, ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Changes the line join properties of the selected join of walls.
    fn set_join_line(&mut self, change: impl FnOnce(&mut bim_core::LineJoin)) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let mut joined = c.clone();
        change(&mut joined.line);
        if joined == *c {
            return;
        }
        let mut changed = e.clone();
        changed.shape = Shape::Connection(joined);
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Turns the selected join round: its other member becomes the primary (the one that runs
    /// through).
    fn swap_join(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let mut changed = e.clone();
        changed.shape = Shape::Connection(ConnectionDef { primary: c.secondary, secondary: c.primary, ..c.clone() });
        self.modeller.refusal = None;
        self.change_element(changed);
    }

    /// Gives opening `index` of the selected timber frame the framing of its type again.
    fn reset_opening_framing(&mut self, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        if let Some(o) = s.openings.get_mut(index).filter(|o| o.framing.is_some()) {
            o.framing = None;
            self.modeller.refusal = None;
            self.change_shape(&e, shape);
        }
    }

    /// Asks for a joint between two prefab units of the selected timber frame: on the stud line
    /// nearest the middle of the longest unit it has now where a joint can be made.
    fn add_break(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let Ok(units) = bim_core::system::joined_units(&self.modeller.model, &e) else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        let Some(longest) = (0..units.len()).max_by(|a, b| units[*a].total_cmp(&units[*b])) else { return };
        let (from, length) = (units[..longest].iter().sum::<f64>(), units[longest]);
        let bay = s.spacing.x.max(bim_core::LINEAR_TOLERANCE);
        // the stud lines inside that unit, the one nearest its middle first
        let mut lines: Vec<f64> = (1..).map(|k| k as f64 * bay).skip_while(|u| *u <= from + bay / 2.0).take_while(|u| *u < from + length - bay / 2.0).collect();
        lines.sort_by(|a, b| (a - from - length / 2.0).abs().total_cmp(&(b - from - length / 2.0).abs()));
        let fits = |at: f64| {
            let mut tried = s.clone();
            tried.breaks.push(at);
            bim_core::system::units(&tried).is_ok()
        };
        self.modeller.refusal = None;
        match lines.into_iter().find(|at| fits(*at)) {
            Some(at) => {
                s.breaks.push(at);
                self.change_shape(&e, shape);
            }
            None => self.modeller.refusal = Some(bim_core::Refusal::NoUnitJoint),
        }
    }

    /// Takes back joint `index` of those asked for in the selected timber frame.
    fn remove_break(&mut self, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        let Shape::System(s) = &mut shape else { return };
        if index < s.breaks.len() {
            s.breaks.remove(index);
            self.modeller.refusal = None;
            self.change_shape(&e, shape);
        }
    }

    /// Removes opening `index` of the selected wall or timber frame.
    fn remove_opening(&mut self, index: usize) {
        let Some(e) = self.defined().cloned() else { return };
        let mut shape = e.shape_in_project(&self.modeller.model.grid);
        if let Some(openings) = openings_mut(&mut shape).filter(|o| index < o.len()) {
            openings.remove(index);
            self.change_shape(&e, shape);
        }
    }
}
