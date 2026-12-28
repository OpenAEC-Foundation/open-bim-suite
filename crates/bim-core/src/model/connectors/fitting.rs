//! What the elements of a connection do in it, and what a connector is asked to be made of.

use super::*;
use bim_library::joint::fit::{Picked, Role, Section};
use bim_library::ProfileShape;
use crate::EdgeFinish;

/// How wide a lying member is at the least to count as a slab: over 600 mm, and twice its depth.
const SLAB_WIDTH: f64 = 0.6;

/// The width and depth of the block round an outline: a hollow slab is drawn as one.
fn block(mut outline: impl Iterator<Item = DVec2>) -> Option<(f64, f64)> {
    let first = outline.next()?;
    let (lo, hi) = outline.fold((first, first), |(lo, hi), q| (lo.min(q), hi.max(q)));
    Some(((hi - lo).x, (hi - lo).y))
}

/// The section of `profile`, and its width and depth where it is a block.
fn section(profile: &crate::ProfileDef) -> (Section, Option<(f64, f64)>) {
    use crate::ProfileDef as P;
    match profile {
        P::ISection { .. } => (Section::Web, None),
        P::Rectangle { width, height } => (Section::Other, Some((*width, *height))),
        P::Circle { .. } => (Section::Other, None),
        P::Polygon { outer, .. } => (Section::Unknown, block(outer.iter().copied())),
        P::Catalogue { shape, .. } => match shape {
            ProfileShape::I { .. } | ProfileShape::U { .. } | ProfileShape::T { .. } => (Section::Web, None),
            ProfileShape::Chs { .. } => (Section::RoundTube, None),
            ProfileShape::Rhs { .. } => (Section::Tube, None),
            ProfileShape::Rectangle { width, depth } => (Section::Other, Some((*width, *depth))),
            ProfileShape::Polygon { outer, .. } => (Section::Unknown, block(outer.iter().map(|q| (*q).into()))),
            _ => (Section::Other, None),
        },
    }
}

impl Model {
    /// The elements `ids` summed up for what a connector asks of them (see
    /// [`Joint::suits`](bim_library::joint::Joint::suits)). Of what they are is not known here:
    /// their types say so.
    pub fn picked(&self, ids: &[ElementId]) -> Picked {
        let mut picked = Picked::default();
        for e in ids.iter().filter_map(|id| self.get(*id)) {
            match &e.shape {
                Shape::Linear(l) if e.linear_kind().is_some_and(LinearKind::is_member) => {
                    let (section, block) = section(&l.profile);
                    let axis = l.end - l.start;
                    // a hollow slab by itself, or a wide one
                    if axis.z.abs() < 0.02 * axis.length() && block.is_some_and(|(w, d)| w >= SLAB_WIDTH && w >= 2.0 * d) {
                        (picked.count, picked.floors) = (picked.count + 1, picked.floors + 1);
                    } else {
                        picked.member(axis, section);
                        // which way the web of a column runs: the depth of its section
                        if let (Section::Web, Ok((axes, _))) = (section, crate::element::linear_axes(l)) {
                            if axes.z.z.abs() > 0.866 {
                                picked.web(axes.y);
                            }
                        }
                    }
                    continue;
                }
                Shape::Planar(p) if matches!(p.form, PlanarForm::Wall { .. }) => picked.walls += 1,
                Shape::Planar(p) if matches!(p.form, PlanarForm::Slab { slope: None, .. }) => picked.floors += 1,
                Shape::System(s) if s.lies() => {
                    picked.floors += 1;
                    picked.laid += usize::from(!crate::system::planks(s).is_empty());
                }
                _ => {}
            }
            picked.count += 1;
        }
        picked
    }

    /// The members of connection `c` in their order, each with what it does in it; empty for a
    /// kind that joins nothing (a cut, a cap, members kept apart).
    pub fn roles(&self, c: &ConnectionDef) -> Vec<(ElementId, Role)> {
        let all = |first: Role, rest: Role| c.members().enumerate().map(|(k, id)| (id, if k == 0 { first } else { rest })).collect();
        // planar elements: mitred, bevelled or halved none runs through
        if c.line.finish.is_some_and(|f| f != EdgeFinish::Square) && !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Apart) {
            return all(Role::Stops, Role::Stops);
        }
        match &c.kind {
            ConnectionKind::Joint(j) if j.members == 1 => Vec::new(),
            ConnectionKind::Joint(j) => c
                .members()
                .enumerate()
                // on a support lie floors; what else is among them goes through these
                .filter_map(|(k, id)| Some((id, if k > 0 && j.form == Form::Infill && !self.is_floor(id) { Role::RunsThrough } else { j.role(k)? })))
                .collect(),
            ConnectionKind::BasePlate(_) => all(Role::Carries, Role::Carried),
            ConnectionKind::Butt | ConnectionKind::ButtToProfile | ConnectionKind::EndPlate(_) | ConnectionKind::FinPlate(_) | ConnectionKind::Gusset(_) | ConnectionKind::Steps | ConnectionKind::Tee(_) => all(Role::RunsThrough, Role::Stops),
            ConnectionKind::Mitre | ConnectionKind::Splice(_) | ConnectionKind::Bend(_) | ConnectionKind::Transition(_) | ConnectionKind::Coupling(_) => all(Role::Stops, Role::Stops),
            ConnectionKind::Cut | ConnectionKind::Cap(_) | ConnectionKind::Apart => Vec::new(),
        }
    }
}
