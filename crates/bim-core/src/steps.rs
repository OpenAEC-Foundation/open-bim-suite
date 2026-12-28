//! A connection made of the steps of its type ([`bim_library::steps`]), between two linear members
//! of any kind: beams, posts, ducts, pipes. One maker for all of them.

use crate::boolean::difference;
use crate::element::PartSolid;
use crate::join::{butt, JoinResult, Member};
use crate::profile::Profile;
use crate::solid::{Axes, Plane, Solid};
use crate::{Refusal, LINEAR_TOLERANCE};
use bim_library::steps::{Act, Along, Measures, Repeat, Size, Step};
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
    let (mut own, mut holes): (Vec<PartSolid>, Vec<Solid>) = Default::default();
    let mut put = |result: &mut JoinResult, solid: Solid, act: Act, material: &Option<String>| match act {
        Act::Part => own.push(PartSolid { class: PART, solid, material: material.clone() }),
        Act::AddThrough => result.additions.push((0, solid)),
        Act::AddStops => result.additions.push((1, solid)),
        Act::TakeThrough => result.removals.push((0, solid)),
        Act::TakeStops => result.removals.push((1, solid)),
        Act::TakeBoth => result.removals.extend([(0, solid.clone()), (1, solid)]),
    };
    for step in steps {
        match step {
            Step::Stop { gap } => result.trims.push((1, which, Plane { point: face.point + out * gap.at(&joint.m), normal: face.normal })),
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
    for hole in holes {
        for part in &mut own {
            if crate::model::overlaps(&part.solid, &hole) {
                part.solid = difference(&part.solid, std::slice::from_ref(&hole))?;
            }
        }
        result.removals.extend([(0, hole.clone()), (1, hole)]);
    }
    result.parts.extend(own);
    Ok(result)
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
        let mut add = |m: &mut Model, shape| m.add(Element::in_project(&grid, "e", None, shape));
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
