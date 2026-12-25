//! Where a run of the building services goes through a wall, a slab or a framed wall, and the
//! sleeve a round one goes through there.

use crate::cast_in::{ray_face, CastIn, CastInKind, SLEEVE_WALL};
use crate::element::linear_axes;
use crate::{Element, ElementId, Model, PlanarDef, PlanarForm, PointDef, PointRole, Refusal, Shape};
use glam::{DVec2, DVec3};

/// How far a run may lean from square to a face and still get a hole in it: the cosine.
const LEAN: f64 = 0.5;

/// Where a run goes through a wall or a floor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    pub host: ElementId,
    /// The middle of the hole it needs, on the face where the run goes in (project coordinates).
    pub at: DVec3,
    /// The outward normal of that face.
    pub normal: DVec3,
    /// How far the hole goes, square to the face.
    pub thick: f64,
    /// The room the run takes on the face, across (x in a floor) and up (y in a floor); more than
    /// its own size where it does not go through square.
    pub size: DVec2,
    /// Whether the run is round.
    pub round: bool,
}

/// Whether a run can go through `e`: a wall, a slab, or a system of framing or planks.
fn can_be_crossed(e: &Element) -> bool {
    matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. } | PlanarForm::Slab { .. }, .. }) | Shape::System(_))
}

impl Model {
    /// Where run `id` goes through a wall or a floor from one face to the other, from its start
    /// on. Where there is an opening or a sleeve already it goes through nothing.
    pub fn crossings(&self, id: ElementId) -> Result<Vec<Crossing>, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let Shape::Linear(line) = e.shape_in_project(&self.grid) else { return Err(Refusal::NotLinear) };
        let (axes, length) = linear_axes(&line)?;
        let (from, dir) = (axes.origin, axes.z);
        let profile = line.profile.profile()?;
        let outer = profile.outer();
        let middle = outer.iter().sum::<DVec2>() / outer.len() as f64;
        let radius = outer[0].distance(middle);
        let round = outer.len() > 8 && outer.iter().all(|p| (p.distance(middle) - radius).abs() < 1e-4 * radius.max(1.0));
        let mut found: Vec<(f64, Crossing)> = Vec::new();
        for host in self.iter().filter(|h| h.id != id && can_be_crossed(h)) {
            if self.roughly(host).is_some_and(|(lo, hi)| {
                let (a, b) = (line.start.min(line.end), line.start.max(line.end));
                a.cmpgt(hi).any() || b.cmplt(lo).any()
            }) {
                continue;
            }
            let Ok(parts) = self.evaluate(host.id) else { continue };
            let offset = self.grid.origin(host.tile);
            // through every layer: in at the first face, out at the last
            let (mut enter, mut leave): (Option<(f64, DVec3)>, f64) = (None, 0.0);
            for part in &parts {
                let Some((t, normal)) = ray_face(&part.solid, offset, from, dir, true) else { continue };
                let Some((out, _)) = ray_face(&part.solid, offset, from + dir * (t + 1e-6), dir, false) else { continue };
                if enter.is_none_or(|(first, _)| t < first) {
                    enter = Some((t, normal));
                }
                leave = leave.max(t + out + 1e-6);
            }
            let Some((enter, normal)) = enter else { continue };
            let lean = -dir.dot(normal);
            if leave > length || lean < LEAN {
                continue;
            }
            let thick = (leave - enter) * lean;
            let half = from + dir * (enter + leave) / 2.0;
            let at = half + normal * thick / 2.0;
            // across and up on the face, and every corner of the run followed to both faces
            let (across, up) = if normal.z.abs() > 0.9 { (DVec3::X, DVec3::Y) } else { let u = DVec3::Z.cross(normal).normalize(); (u, normal.cross(u)) };
            let mut size = DVec2::ZERO;
            for corner in outer {
                let corner = axes.point(*corner);
                for depth in [0.0, thick] {
                    let s = (at - normal * depth - corner).dot(normal) / dir.dot(normal);
                    let q = corner + dir * s - at;
                    size = size.max(DVec2::new(q.dot(across).abs(), q.dot(up).abs()) * 2.0);
                }
            }
            found.push((enter, Crossing { host: host.id, at, normal, thick, size, round }));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(found.into_iter().map(|(_, c)| c).collect())
    }

    /// The sleeve a round run goes through at `c`, with `clearance` free all round it: a tube as
    /// long as the host is thick, that takes its hole out of it. Not yet in the model, and without
    /// a name.
    pub fn sleeve_at(&self, c: &Crossing, clearance: f64) -> Element {
        // in whole millimetres
        let across = ((c.size.max_element() + 2.0 * (clearance + SLEEVE_WALL)) * 1000.0 - 1e-3).ceil() / 1000.0;
        let size = DVec3::new(across, across, c.thick);
        let kind = CastInKind::Sleeve;
        let shape = Shape::Point(PointDef { at: c.at, rotation: 0.0, size, opening: None, mirrored: false, role: PointRole::CastIn });
        let mut sleeve = Element::in_project(&self.grid, "", self.get(c.host).and_then(|h| h.level.clone()), shape);
        sleeve.cast_in = Some(CastIn { kind, host: c.host, axis: -c.normal, designation: kind.designation(size), neck: None });
        sleeve
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LinearDef, LinearRole, ProfileDef, SlabRole};

    fn wall(m: &mut Model, start: [f64; 2], end: [f64; 2]) -> ElementId {
        let form = PlanarForm::Wall { start: start.into(), end: end.into(), base: 0.0, height: 3.0 };
        m.add(Element::in_project(&m.grid, "Wall", None, Shape::Planar(PlanarDef { form, thickness: 0.2, openings: Vec::new(), build_up: None }))).unwrap()
    }

    fn floor(m: &mut Model, top: f64) -> ElementId {
        let outline = [[-1.0, -4.0], [9.0, -4.0], [9.0, 4.0], [-1.0, 4.0]].map(DVec2::from).to_vec();
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top, role: SlabRole::Floor, bulges: Vec::new(), slope: None };
        m.add(Element::in_project(&m.grid, "Floor", None, Shape::Planar(PlanarDef { form, thickness: 0.25, openings: Vec::new(), build_up: None }))).unwrap()
    }

    fn run(m: &mut Model, start: [f64; 3], end: [f64; 3], profile: ProfileDef) -> ElementId {
        let line = LinearDef { start: start.into(), end: end.into(), profile, roll: 0.0, role: LinearRole::Pipe };
        m.add(Element::in_project(&m.grid, "Run", None, Shape::Linear(line))).unwrap()
    }

    fn volume(m: &Model, id: ElementId) -> f64 {
        m.evaluate(id).unwrap().iter().map(|p| p.solid.volume()).sum()
    }

    #[test]
    fn a_pipe_goes_through_the_walls_and_floors_on_its_way_and_a_sleeve_makes_room_once() {
        let mut m = Model::default();
        let first = wall(&mut m, [2.0, -2.0], [2.0, 2.0]);
        let second = wall(&mut m, [6.0, -2.0], [6.0, 2.0]);
        let slab = floor(&mut m, 4.0);
        // it ends in the second wall, so it goes through the first alone
        let stops = run(&mut m, [0.0, 1.0, 1.0], [6.0, 1.0, 1.0], ProfileDef::Circle { diameter: 0.1 });
        assert_eq!(m.crossings(stops).unwrap().iter().map(|c| c.host).collect::<Vec<_>>(), [first]);
        let pipe = run(&mut m, [8.0, 0.0, 1.0], [0.0, 0.0, 1.0], ProfileDef::Circle { diameter: 0.1 });
        let riser = run(&mut m, [4.0, 0.0, 1.0], [4.0, 0.0, 6.0], ProfileDef::Circle { diameter: 0.1 });
        let through = m.crossings(pipe).unwrap();
        assert_eq!(through.iter().map(|c| c.host).collect::<Vec<_>>(), [second, first], "from its start on");
        let c = through[0];
        assert!(c.round && c.at.distance(DVec3::new(6.1, 0.0, 1.0)) < 1e-6 && c.normal.distance(DVec3::X) < 1e-9, "{c:?}");
        assert!((c.thick - 0.2).abs() < 1e-5 && (c.size - DVec2::splat(0.1)).abs().max_element() < 1e-3, "{c:?}");
        let up = m.crossings(riser).unwrap();
        assert!(up.len() == 1 && up[0].host == slab && (up[0].thick - 0.25).abs() < 1e-5 && (up[0].at.z - 3.75).abs() < 1e-6, "{up:?}");
        // the sleeves, with a centimetre round the pipe
        for (host, c, diameter) in [(second, through[0], 0.128), (slab, up[0], 0.128)] {
            let whole = volume(&m, host);
            let sleeve = m.add(m.sleeve_at(&c, 0.01)).unwrap();
            let Shape::Point(p) = &m.get(sleeve).unwrap().shape else { panic!("a point element") };
            assert!((p.size.x - diameter).abs() < 1.1e-3, "{}", p.size.x);
            let hole = std::f64::consts::PI / 4.0 * p.size.x * p.size.x * c.thick;
            assert!((whole - volume(&m, host) - hole).abs() < 0.03 * hole);
        }
        // and there is nothing more to make there
        assert_eq!(m.crossings(pipe).unwrap().iter().map(|c| c.host).collect::<Vec<_>>(), [first]);
        assert!(m.crossings(riser).unwrap().is_empty());
    }

    #[test]
    fn a_run_that_leans_needs_a_larger_hole_and_one_along_the_wall_none() {
        let mut m = Model::default();
        wall(&mut m, [2.0, -4.0], [2.0, 4.0]);
        // 45° in plan: its width over the cosine, and once the thickness of the wall
        let duct = run(&mut m, [0.0, -2.0, 1.0], [4.0, 2.0, 1.0], ProfileDef::Rectangle { width: 0.4, height: 0.2 });
        let c = m.crossings(duct).unwrap()[0];
        assert!(!c.round && (c.size.x - (0.4 * 2f64.sqrt() + 0.2)).abs() < 1e-5 && (c.size.y - 0.2).abs() < 1e-5, "{c:?}");
        assert!(c.at.distance(DVec3::new(1.9, 0.0, 1.0)) < 1e-5, "{c:?}");
        let along = run(&mut m, [1.5, -3.0, 2.0], [2.5, 3.0, 2.0], ProfileDef::Circle { diameter: 0.05 });
        assert!(m.crossings(along).unwrap().is_empty());
    }
}
