//! A connection made of the steps of its type ([`bim_library::steps`]), between two linear members
//! of any kind: beams, posts, ducts, pipes. One maker for all of them.

use crate::boolean::difference;
use crate::element::PartSolid;
use crate::join::{axis_on, butt, end_welds, JoinResult, Member};
use crate::profile::Profile;
use crate::solid::{Axes, Plane, Solid};
use crate::{Refusal, LINEAR_TOLERANCE};
use bim_library::steps::{of_branch, Act, Along, Measures, Repeat, Size, Step};
use glam::{DVec2, DVec3};

/// The class of a part made by a step.
const PART: &str = "IfcDiscreteAccessory";

/// The directions of a joint and what its sizes are measured by.
struct Joint {
    /// Where the axis of the one that stops meets the face; out, across, up.
    axes: Axes,
    m: Measures,
}

impl Joint {
    fn dir(&self, along: Along) -> DVec3 {
        match along {
            Along::Out => self.axes.x,
            Along::Across => self.axes.y,
            Along::Up => self.axes.z,
        }
    }

    fn by(&self, at: &[Size; 3]) -> DVec3 {
        let [x, y, z] = at.map(|s| s.at(&self.m));
        self.axes.x * x + self.axes.y * y + self.axes.z * z
    }

    /// The middles of what stands at `at`, as often as `repeat` says.
    fn places(&self, at: &[Size; 3], repeat: &Repeat) -> Vec<DVec3> {
        let (first, by) = (self.axes.origin + self.by(at), self.by(&repeat.by));
        (0..repeat.count).map(|k| first + by * (f64::from(k) - f64::from(repeat.count - 1) / 2.0)).collect()
    }

    fn block(&self, middle: DVec3, size: &[Size; 3]) -> Result<Solid, Refusal> {
        let [x, y, z] = size.map(|s| s.at(&self.m));
        if [x, y, z].iter().any(|v| *v <= LINEAR_TOLERANCE) {
            return Err(Refusal::NotPositive);
        }
        let axes = Axes::new(middle - self.axes.z * (z / 2.0), self.axes.x, self.axes.z)?;
        Solid::extrude(&Profile::rectangle(x, y)?, &axes, z)
    }

    fn rod(&self, middle: DVec3, along: Along, diameter: f64, length: f64) -> Result<Solid, Refusal> {
        if length <= LINEAR_TOLERANCE {
            return Err(Refusal::NotPositive);
        }
        let dir = self.dir(along);
        Solid::extrude(&Profile::circle(diameter)?, &Axes::new(middle - dir * (length / 2.0), dir.any_orthonormal_vector(), dir)?, length)
    }
}

/// The box round a profile.
fn bounds(profile: &Profile) -> (DVec2, DVec2) {
    profile.outer().iter().fold((DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// What `steps` do to `first`, which runs through, and `second`, which stops at its face.
pub(crate) fn make(steps: &[Step], first: &Member, second: &Member) -> Result<JoinResult, Refusal> {
    let (mut result, made) = branch(steps, 0, first, second)?;
    result.parts.extend(made.finished()?);
    Ok(result)
}

/// The parts that the steps make, and the holes of the bolts, which go through the parts made for
/// every member of the joint.
#[derive(Default)]
pub(crate) struct Made {
    own: Vec<PartSolid>,
    holes: Vec<Solid>,
}

impl Made {
    pub(crate) fn add(&mut self, other: Made) {
        self.own.extend(other.own);
        self.holes.extend(other.holes);
    }

    /// The parts with the holes in them.
    pub(crate) fn finished(mut self) -> Result<Vec<PartSolid>, Refusal> {
        for part in &mut self.own {
            for hole in &self.holes {
                if crate::model::overlaps(&part.solid, hole) {
                    part.solid = difference(&part.solid, std::slice::from_ref(hole))?;
                }
            }
        }
        Ok(self.own)
    }
}

/// What `steps` do to `first`, which runs through, and `second`, which stops at its face as the
/// `branch`th that does, counted from 0: as members 0 and 1 of the result.
pub(crate) fn branch(steps: &[Step], branch: usize, first: &Member, second: &Member) -> Result<(JoinResult, Made), Refusal> {
    if steps.is_empty() {
        return Err(Refusal::Empty);
    }
    let (which, face) = butt(first, second)?;
    let out = -face.normal;
    let (lo, hi) = bounds(&second.profile);
    let middle = second.axes.point((lo + hi) / 2.0);
    let up = second.axes.y - out * second.axes.y.dot(out);
    let origin = middle + second.axes.z * ((face.point - middle).dot(out) / second.axes.z.dot(out));
    let deep = |dir: DVec3| first.profile.support(DVec2::new(dir.dot(first.axes.x), dir.dot(first.axes.y)));
    let joint = Joint { axes: Axes::new(origin, out, up)?, m: Measures { width: hi.x - lo.x, height: hi.y - lo.y, depth: deep(out) + deep(-out) } };
    let mut result = JoinResult::default();
    let Made { mut own, mut holes } = Made::default();
    // (one of its own takes the place of the one for each)
    let gap = of_branch(steps, branch).filter_map(|s| if let Step::Stop { gap } = s { Some(gap.at(&joint.m)) } else { None }).last();
    let end = Plane { point: face.point + out * gap.unwrap_or(0.0), normal: face.normal };
    result.trims.extend(gap.map(|_| (1, which, end)));
    let mut welds = Vec::new();
    let mut put = |result: &mut JoinResult, solid: Solid, act: Act, material: &Option<String>| match act {
        Act::Part => own.push(PartSolid { class: PART, solid, material: material.clone() }),
        Act::AddThrough => result.additions.push((0, solid)),
        Act::AddStops => result.additions.push((1, solid)),
        Act::TakeThrough => result.removals.push((0, solid)),
        Act::TakeStops => result.removals.push((1, solid)),
        Act::TakeBoth => result.removals.extend([(0, solid.clone()), (1, solid)]),
    };
    for step in of_branch(steps, branch) {
        match step {
            Step::Stop { .. } | Step::For { .. } => {}
            Step::Weld { throat } => {
                let (at, into) = axis_on(second, which, end.point, out);
                end_welds(second, at, into, *throat, &mut welds)?;
            }
            Step::Block { at, size, act, material, repeat } => {
                for place in joint.places(at, repeat) {
                    put(&mut result, joint.block(place, size)?, *act, material);
                }
            }
            Step::Rod { at, along, diameter, length, act, material, repeat } => {
                for place in joint.places(at, repeat) {
                    put(&mut result, joint.rod(place, *along, *diameter, length.at(&joint.m))?, *act, material);
                }
            }
            Step::Bolt { at, along, diameter, hole, grip, repeat } => {
                let grip = grip.at(&joint.m);
                for place in joint.places(at, repeat) {
                    // (a hair longer than what it holds, so it opens both sides)
                    holes.push(joint.rod(place, *along, *hole, grip + 0.002)?);
                    result.bolted(*diameter, place, joint.dir(*along), -grip / 2.0, grip / 2.0)?;
                }
            }
        }
    }
    result.removals.extend(holes.iter().flat_map(|hole| [(0, hole.clone()), (1, hole.clone())]));
    result.parts.extend(welds);
    Ok((result, Made { own, holes }))
}

#[cfg(test)]
mod tests {
    use crate::element::{LinearDef, LinearRole, Shape};
    use crate::{ConnectionDef, ConnectionKind, Element, ElementId, Model, ProfileDef, Refusal, TileGrid};
    use bim_library::steps::{housed, on_a_bearer, Act, Along, Repeat, Size, Step};
    use glam::DVec3;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    /// A post of 200 × 200 and a beam of 100 × 300 from its middle, 2 m long, joined by `steps`.
    fn joined(steps: Vec<Step>, role: LinearRole) -> Result<(Model, [ElementId; 3]), Refusal> {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let add = |m: &mut Model, shape| m.add(Element::in_project(&grid, "e", None, shape));
        let member = |start: DVec3, end: DVec3, width: f64, height: f64| Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width, height }, roll: 0.0, role });
        let post = add(&mut m, member(DVec3::ZERO, DVec3::new(0.0, 0.0, 3.0), 0.2, 0.2))?;
        let beam = add(&mut m, member(DVec3::new(0.0, 0.0, 2.0), DVec3::new(2.0, 0.0, 2.0), 0.1, 0.3))?;
        let j = add(&mut m, Shape::Connection(ConnectionDef { steps, ..ConnectionDef::new(ConnectionKind::Steps, post, beam) }))?;
        Ok((m, [post, beam, j]))
    }

    #[test]
    fn a_member_is_housed_as_the_steps_say_whatever_it_is() {
        for role in [LinearRole::Member, LinearRole::Duct] {
            let (m, [post, beam, j]) = joined(housed(), role).unwrap();
            // 20 mm into the face at x = 0.1, its whole section out of the post
            let room = 0.02 * 0.1 * 0.3;
            assert!(close(volume(&m, beam), 1.92 * 0.03) && close(volume(&m, post), 0.12 - room), "{role:?} {} {}", volume(&m, beam), volume(&m, post));
            assert!(m.evaluate(j).unwrap().is_empty());
        }
    }

    #[test]
    fn a_bearer_and_its_screws_are_parts_of_the_connection() {
        let (m, [post, beam, j]) = joined(on_a_bearer(), LinearRole::Member).unwrap();
        assert!(close(volume(&m, beam), 1.9 * 0.03) && close(volume(&m, post), 0.12));
        let parts = m.evaluate(j).unwrap();
        assert_eq!(parts.len(), 3);
        // under the beam, against the post
        let bearer = &parts[0].solid.positions;
        assert!(close(parts[0].solid.volume(), 0.05 * 0.05 * 0.1));
        assert!(bearer.iter().all(|p| (0.1 - 1e-9..=0.15 + 1e-9).contains(&p.x) && (1.8 - 1e-9..=1.85 + 1e-9).contains(&p.z)), "{bearer:?}");
    }

    #[test]
    fn a_node_of_three_shares_a_plate_and_each_that_stops_is_welded() {
        let mut m = Model::new(TileGrid::default());
        let grid = m.grid;
        let mut add = |shape| m.add(Element::in_project(&grid, "e", None, shape)).unwrap();
        let mut member = |start: DVec3, end: DVec3, size: f64| add(Shape::Linear(LinearDef { start, end, profile: ProfileDef::Rectangle { width: size, height: size }, roll: 0.0, role: LinearRole::Member }));
        let post = member(DVec3::ZERO, DVec3::new(0.0, 0.0, 4.0), 0.2);
        let ends = [DVec3::new(2.0, 0.0, 2.0), DVec3::new(-2.0, 0.0, 2.0)];
        let beams = ends.map(|end| member(DVec3::new(0.0, 0.0, 2.0), end, 0.1));
        // each welded to the post, the second 50 mm from it on a plate through the post that is
        // made once, for the first, with a bolt of the second through it
        let steps = vec![
            Step::Stop { gap: Size::NONE },
            Step::Weld { throat: 0.005 },
            Step::For { member: 1 },
            Step::Block { at: [Size::deep(-0.5, 0.0), Size::wide(0.5, 0.005), Size::NONE], size: [Size::deep(1.0, 0.4), Size::of(0.01), Size::high(1.0, 0.0)], act: Act::Part, material: Some("steel".into()), repeat: Repeat::default() },
            Step::For { member: 2 },
            Step::Stop { gap: Size::of(0.05) },
            Step::Bolt { at: [Size::of(0.12), Size::NONE, Size::NONE], along: Along::Across, diameter: 0.016, hole: 0.018, grip: Size::wide(1.0, 0.02), repeat: Repeat::default() },
        ];
        bim_library::steps::check(&steps).unwrap();
        let def = ConnectionDef { steps, others: vec![beams[1]], ..ConnectionDef::new(ConnectionKind::Steps, post, beams[0]) };
        let j = add(Shape::Connection(def));
        let hole = std::f64::consts::PI * 0.009 * 0.009 * 0.1;
        assert!(close(volume(&m, beams[0]), 1.9 * 0.01), "{}", volume(&m, beams[0]));
        let short = 1.85 * 0.01 - volume(&m, beams[1]);
        assert!((short - hole).abs() < 0.05 * hole, "{short}");
        assert_eq!(m.bolts(j).len(), 1);
        let parts = m.evaluate(j).unwrap();
        let plates: Vec<_> = parts.iter().filter(|p| p.class == super::PART).collect();
        assert_eq!(plates.len(), 1, "one plate for the two");
        assert!(plates[0].solid.volume() < 0.6 * 0.01 * 0.1 - 1e-7, "with the hole of the bolt of the second");
        // two along the flanges and two beside the web of each of them
        assert_eq!(parts.iter().filter(|p| p.class == "IfcFastener").count(), 8);
    }

    #[test]
    fn bolts_go_through_the_plate_and_the_members_and_are_counted() {
        // a plate beside the beam and into a slot of the post, two bolts across through it
        let steps = vec![
            Step::Stop { gap: Size::of(0.01) },
            Step::Block { at: [Size::of(0.06), Size::wide(0.5, 0.005), Size::NONE], size: [Size::of(0.12), Size::of(0.01), Size::high(0.6, 0.0)], act: Act::Part, material: Some("steel".into()), repeat: Repeat::default() },
            Step::Bolt { at: [Size::of(0.07), Size::of(0.005), Size::NONE], along: Along::Across, diameter: 0.016, hole: 0.018, grip: Size::wide(1.0, 0.01), repeat: Repeat::up(2, Size::of(0.08)) },
        ];
        let (m, [_, beam, j]) = joined(steps, LinearRole::Member).unwrap();
        assert_eq!(m.bolts(j).len(), 2);
        let plate = m.evaluate(j).unwrap().into_iter().find(|p| p.class == super::PART).unwrap();
        assert!(plate.solid.volume() < 0.12 * 0.01 * 0.18 - 1e-7, "holes in the plate");
        assert!(volume(&m, beam) < 1.89 * 0.03 - 1e-6, "holes in the beam");
        assert!(joined(Vec::new(), LinearRole::Member).is_err(), "no steps, no connection");
    }
}
