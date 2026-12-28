//! What a change of the model touches: the elements whose solids or connections may differ
//! between two states of a model, so that what is shown of the others can be kept.
//!
//! An element's solids follow from its own definition and from a few others:
//!
//! - **A wall, a building system, a door or a window** also from the walls, systems, doors and
//!   windows near it: a wall is cut to the corner it makes with the walls at its ends, a door or a
//!   window cuts every wall it stands in, a system ends at the system it meets.
//! - **Any element** from the connections it is a member of, and from the other member of each: a
//!   butt gives a beam its end plane, a cut takes the cutter's body out of its target.
//! - **A sleeve or an opening that is fire stopped** from the runs that go through it.
//! - **A flexible run** from what its ends are on.
//!
//! Nothing else: a floor, a roof, a stair, a column or an object away from any connection is made
//! from its own definition alone.

use crate::element::{Element, ElementId, PlanarForm, Shape};
use crate::model::{Kind, Model};
use crate::ConnectionKind;
use glam::DVec3;
use std::collections::BTreeSet;

/// How far apart two of them may lie and still count as near (metres): more than a wall's
/// thickness and the reach of a corner's cut.
const NEAR: f64 = 0.75;

/// The box an element that meets its neighbours by itself takes up, in the project's own
/// coordinates; `None` for one that does not (see the module).
fn reach(model: &Model, e: &Element) -> Option<(DVec3, DVec3)> {
    let origin = model.grid.origin(e.tile);
    let (lo, hi) = match &e.shape {
        Shape::Planar(p) => {
            let PlanarForm::Wall { start, end, base, height } = &p.form else { return None };
            // (an arc reaches out past the line between its ends)
            let by = p.total_thickness() / 2.0 + e.arc().map_or(0.0, |_| start.distance(*end) / 2.0);
            let half = DVec3::new(by, by, 0.0);
            (start.min(*end).extend(*base) - half, start.max(*end).extend(base + height) + half)
        }
        Shape::System(s) => {
            // (the outline of a standing one is in its own face; a lying one goes across its line)
            let lies = s.lies();
            let across = if lies { (s.end - s.start).normalize_or_zero().perp() * s.height } else { glam::DVec2::ZERO };
            let outline = if lies { &s.outline[..] } else { &[] };
            let points = || [s.start, s.end, s.start + across, s.end + across].into_iter().chain(outline.iter().copied());
            let lo = points().fold(s.start, |a, b| a.min(b));
            let hi = points().fold(s.start, |a, b| a.max(b));
            let thick = s.member.max_element().max(s.panel);
            // a lying one's height is how far it lies under or over its base
            (lo.extend(s.base - s.height.abs() - thick) - DVec3::new(thick, thick, 0.0), hi.extend(s.base + s.height.abs() + thick) + DVec3::new(thick, thick, 0.0))
        }
        Shape::Point(p) if p.opening.is_some() => {
            let half = p.size.x.max(p.size.y) / 2.0;
            (p.at - DVec3::new(half, half, 0.0), p.at + DVec3::new(half, half, p.size.z))
        }
        _ => return None,
    };
    Some((lo + origin, hi + origin))
}

fn near(a: &(DVec3, DVec3), b: &(DVec3, DVec3)) -> bool {
    (a.0 - NEAR).cmple(b.1).all() && (b.0 - NEAR).cmple(a.1).all()
}

/// Whether `now` and `was` differ in the bars in their concrete and in nothing else, and no
/// other element looks at those: the starters of a wall stand on the top net of its floor.
fn only_bars(now: &Element, was: &Element) -> bool {
    let bars = |e: &Element| (e.reinforcement, e.nets, e.extras.clone());
    let floor = matches!(&now.shape, Shape::Planar(p) if !matches!(p.form, PlanarForm::Wall { .. }));
    if bars(now) == bars(was) || floor {
        return false;
    }
    let mut same = was.clone();
    (same.reinforcement, same.nets, same.extras) = bars(now);
    same == *now
}

/// Whether `now` and `was` differ in what is only said of them (the name, the mark, the loads of
/// a floor) and in nothing else: no solid follows from those. Of a connection its members say it
/// too, so it is none of these.
pub(crate) fn only_words(now: &Element, was: &Element) -> bool {
    if matches!(now.shape, Shape::Connection(_)) || now == was {
        return false;
    }
    let mut same = was.clone();
    (same.name, same.mark, same.loads) = (now.name.clone(), now.mark.clone(), now.loads);
    same == *now
}

impl Model {
    /// The elements of this model whose solids, or whose connections, may differ from those they
    /// had in `before`: what was added or changed, what is near it or joined to it, and what a
    /// cutter among those cuts. `None` when everything may (another tile grid).
    pub fn touched_since(&self, before: &Model) -> Option<BTreeSet<ElementId>> {
        self.touched_and_said_since(before).map(|(mut touched, mut said)| {
            touched.append(&mut said);
            touched
        })
    }

    /// The same in two: those whose solids or connections may differ, and those that kept theirs
    /// and of which only what is said of them (the name, the mark, the loads) is another.
    pub fn touched_and_said_since(&self, before: &Model) -> Option<(BTreeSet<ElementId>, BTreeSet<ElementId>)> {
        if self.grid != before.grid {
            return None;
        }
        // what was added, changed or removed, as it is now and as it was
        let changed = self.differing(before);
        let (said, changed): (Vec<_>, Vec<_>) = changed.into_iter().partition(|(now, was)| now.zip(*was).is_some_and(|(now, was)| only_words(now, was)));
        let mut said: BTreeSet<ElementId> = said.iter().filter_map(|(now, _)| now.map(|e| e.id)).collect();
        // of what differs in its bars alone nothing but itself is made again
        let (bars, changed): (Vec<_>, Vec<_>) = changed.into_iter().partition(|(now, was)| now.zip(*was).is_some_and(|(now, was)| only_bars(now, was)));
        let mut touched: BTreeSet<ElementId> = bars.iter().filter_map(|(now, _)| now.map(|e| e.id)).collect();
        if changed.is_empty() {
            return Some((touched, said));
        }
        let mut boxes: Vec<(DVec3, DVec3)> = Vec::new();
        // a wall up to a roof or a floor that changed (or went) is made again
        let changed_ids: BTreeSet<ElementId> = changed.iter().flat_map(|(a, b)| [a.map(|e| e.id), b.map(|e| e.id)]).flatten().collect();
        touched.extend(changed_ids.iter().flat_map(|id| self.naming(*id).filter(move |e| e.under == Some(*id) || e.on == Some(*id))).map(|e| e.id));
        // what is on a circuit says of which board and what that circuit is called
        touched.extend(changed_ids.iter().flat_map(|id| self.naming(*id).filter(move |e| e.electric.as_ref().and_then(|x| x.on).is_some_and(|(board, _)| board == *id))).map(|e| e.id));
        for (now, was) in &changed {
            for (e, model) in [(now, self), (was, before)] {
                let Some(e) = e else { continue };
                touched.insert(e.id);
                // a cast-in item changed: what holds it is made again (a sleeve cuts it)
                touched.extend(e.cast_in.as_ref().map(|c| c.host));
                // an opening in a floor changed: the floor is made again
                if e.void_form().is_some_and(|f| f.lying) {
                    touched.extend(model.near_element(Kind::Slab, e, 0.0).into_iter().filter(|s| model.lies_in(s, e)).map(|s| s.id));
                }
                // a connection changed: its members are made again
                if let Shape::Connection(c) = &e.shape {
                    touched.extend(c.members());
                }
                boxes.extend(reach(model, e));
            }
        }
        // what stands near something changed
        for around in &boxes {
            for kind in [Kind::Wall, Kind::System, Kind::Opening] {
                let near_it = self.near(kind, around.0.truncate() - NEAR, around.1.truncate() + NEAR);
                touched.extend(near_it.into_iter().filter(|e| reach(self, e).is_some_and(|b| near(&b, around))).map(|e| e.id));
            }
        }
        // the fire stop in a hole leaves out the runs that go through it, and lies in the floors a
        // shaft goes through
        let runs: Vec<(DVec3, DVec3)> = changed
            .iter()
            .flat_map(|(now, was)| [(now, self), (was, before)])
            .filter_map(|(e, model)| {
                let e = e.as_ref().filter(|e| matches!(&e.shape, Shape::Linear(_)) || matches!(&e.shape, Shape::Planar(p) if matches!(p.form, PlanarForm::Slab { .. })))?;
                let (lo, hi) = model.place_of(e)?;
                Some((lo.extend(0.0), hi.extend(0.0)))
            })
            .collect();
        if !runs.is_empty() {
            let stopped = self.iter().filter(|e| e.fire_stop.is_some() && !touched.contains(&e.id)).filter_map(|e| {
                let Shape::Point(p) = &e.shape else { return None };
                let (at, half) = ((p.at + self.grid.origin(e.tile)).truncate(), glam::DVec2::splat(p.size.max_element()));
                runs.iter().any(|(lo, hi)| (at + half).cmpge(lo.truncate()).all() && (at - half).cmple(hi.truncate()).all()).then_some(e.id)
            });
            let stopped: Vec<ElementId> = stopped.collect();
            touched.extend(stopped);
        }
        // a flexible run follows what its ends are on
        let sides: Vec<(Option<&Element>, &Model)> = changed.iter().flat_map(|(now, was)| [(*now, self), (*was, before)]).collect();
        touched.extend(self.hoses_on(&sides));
        // the starters of a wall lie in the floors it meets: they go with a floor that changed
        let starters = |e: &Element| e.extras.iter().any(|x| matches!(x, crate::reinforcement::Extra::Starters { .. }));
        let moved = |e: &Element| self.footings_of(e) != before.footings_of(e);
        for (now, was) in &changed {
            for (floor, model) in [(now, self), (was, before)] {
                let Some(floor) = floor.filter(|e| matches!(&e.shape, Shape::Planar(crate::element::PlanarDef { form: PlanarForm::Slab { .. }, .. }))) else { continue };
                // (the walls there are now, where the floor lies or lay)
                let Some((lo, hi)) = model.place_of(floor) else { continue };
                let walls: Vec<ElementId> = self.near(Kind::Wall, lo - 0.1, hi + 0.1).into_iter().filter(|e| starters(e) && !touched.contains(&e.id) && moved(e)).map(|e| e.id).collect();
                touched.extend(walls);
            }
        }
        // a connection with a member changed: the connection and its other members
        for e in changed_ids.iter().flat_map(|id| self.connections_of(*id)) {
            if let Shape::Connection(c) = &e.shape {
                touched.insert(e.id);
                touched.extend(c.members());
            }
        }
        // a cutter made again cuts its target again (its body follows its neighbours too); a
        // planar element made again is joined again along the lines it meets others at. (A body
        // is made without the cuts in it, so what is cut again goes no further.)
        let mut again: BTreeSet<ElementId> = BTreeSet::new();
        for e in touched.iter().flat_map(|id| self.connections_of(*id)) {
            if let Shape::Connection(c) = &e.shape {
                if c.kind == ConnectionKind::Cut && touched.contains(&c.primary) {
                    again.extend([e.id, c.secondary]);
                } else if crate::line_join::applies(self, c) {
                    again.insert(e.id);
                    again.extend(c.members());
                }
            }
        }
        touched.append(&mut again);
        touched.retain(|id| self.get(*id).is_some());
        said.retain(|id| !touched.contains(id));
        Some((touched, said))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{PlanarDef, PointDef};
    use crate::{ConnectionDef, LinearDef, OpeningKind, ProfileDef};
    use glam::DVec2;

    fn wall(a: (f64, f64), b: (f64, f64)) -> Shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { start: DVec2::new(a.0, a.1), end: DVec2::new(b.0, b.1), base: 0.0, height: 3.0 }, thickness: 0.2, openings: Vec::new(), build_up: None })
    }

    fn add(m: &mut Model, shape: Shape) -> ElementId {
        let grid = m.grid;
        m.add(Element::in_project(&grid, "e", None, shape)).unwrap()
    }

    #[test]
    fn a_change_touches_what_is_near_it_and_what_it_is_joined_to_and_nothing_else() {
        let mut m = Model::default();
        let a = add(&mut m, wall((0.0, 0.0), (5.0, 0.0)));
        let far = add(&mut m, wall((20.0, 0.0), (25.0, 0.0)));
        let above = add(&mut m, wall((0.0, 0.0), (5.0, 0.0)).tap(|s| if let Shape::Planar(p) = s { p.form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(5.0, 0.0), base: 6.0, height: 3.0 } }));
        let beam = |to: (f64, f64)| Shape::Linear(LinearDef { start: DVec3::new(4.0, 10.0, 3.0), end: DVec3::new(to.0, to.1, 3.0), profile: ProfileDef::Rectangle { width: 0.2, height: 0.3 }, roll: 0.0, role: Default::default() });
        let (b1, b2) = (add(&mut m, beam((0.0, 10.0))), add(&mut m, beam((4.0, 14.0))));
        let before = m.clone();
        assert_eq!(m.touched_since(&before), Some(BTreeSet::new()), "nothing changed");
        // a wall at the corner of the first: both, and not the far one, the one above or a beam
        let b = add(&mut m, wall((5.0, 0.0), (5.0, 4.0)));
        assert_eq!(m.touched_since(&before), Some([a, b].into()));
        // the bars in its concrete are its own: what it is joined to stays as it is
        let mut reinforced = m.clone();
        let mut e = reinforced.get(a).unwrap().clone();
        e.nets = Some(crate::reinforcement::Nets { cover: Some(0.03), bottom: crate::reinforcement::Net { diameter: 0.008, spacing: 0.15 }, top: None, cages: None });
        reinforced.replace(e.clone()).unwrap();
        assert_eq!(reinforced.touched_since(&m), Some([a].into()));
        // so is its mark
        let mut marked = m.clone();
        marked.replace(Element { mark: Some("W1".into()), ..m.get(a).unwrap().clone() }).unwrap();
        assert_eq!(marked.touched_since(&m), Some([a].into()));
        assert_eq!(marked.touched_and_said_since(&m), Some((BTreeSet::new(), [a].into())));
        // unless something near it changed as well
        let mut both = marked.clone();
        both.replace(Element { shape: wall((5.0, 0.0), (5.0, 5.0)), ..m.get(b).unwrap().clone() }).unwrap();
        assert_eq!(both.touched_and_said_since(&m), Some(([a, b].into(), BTreeSet::new())));
        assert!(only_words(marked.get(a).unwrap(), m.get(a).unwrap()) && !only_words(&e, m.get(a).unwrap()));
        // with something else of it changed too, its neighbours are made again
        e.shape = m.get(b).unwrap().shape.clone();
        reinforced.replace(e).unwrap();
        assert!(reinforced.touched_since(&m).unwrap().contains(&b));
        // a door in the first wall: the wall it cuts, and the wall at its corner within reach
        let now = m.clone();
        let door = add(&mut m, Shape::Point(PointDef { at: DVec3::new(2.0, 0.0, 0.0), rotation: 0.0, size: DVec3::new(0.9, 0.04, 2.1), opening: Some(OpeningKind::Door), mirrored: false, role: Default::default() }));
        let touched = m.touched_since(&now).unwrap();
        assert!(touched.contains(&a) && touched.contains(&door) && !touched.contains(&far) && !touched.contains(&above), "{touched:?}");
        // a butt of the beams: both beams and the connection
        let now = m.clone();
        let butt = add(&mut m, Shape::Connection(ConnectionDef::new(ConnectionKind::Butt, b1, b2)));
        assert_eq!(m.touched_since(&now), Some([b1, b2, butt].into()));
        // one beam moved: the other follows through their connection
        let now = m.clone();
        let mut moved = m.get(b2).unwrap().clone();
        moved.shape = beam((4.0, 15.0));
        m.replace(moved).unwrap();
        assert_eq!(m.touched_since(&now), Some([b1, b2, butt].into()));
        // the corner wall removed: the first wall closes its end again
        let now = m.clone();
        m.remove(b);
        assert_eq!(m.touched_since(&now), Some([a].into()), "the door stands away from the corner");
        // another tile grid: everything
        let mut other = m.clone();
        other.grid = crate::TileGrid::new(500).unwrap();
        assert_eq!(other.touched_since(&m), None);
    }

    trait Tap: Sized {
        fn tap(self, f: impl FnOnce(&mut Self)) -> Self;
    }
    impl Tap for Shape {
        fn tap(mut self, f: impl FnOnce(&mut Self)) -> Self {
            f(&mut self);
            self
        }
    }
}
