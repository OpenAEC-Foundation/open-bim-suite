//! Where a run of the building services goes through a wall, a slab or a framed wall, and the
//! sleeve a round one goes through there.

use crate::cast_in::{ray_face, CastIn, CastInKind, SLEEVE_WALL};
use crate::element::linear_axes;
use crate::{Element, ElementId, LinearDef, Model, PlanarDef, PlanarForm, PointDef, PointRole, Refusal, Shape};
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
    /// The room the run takes on the face with its insulation, across (x in a floor) and up (y in
    /// a floor); more than its own size where it does not go through square.
    pub size: DVec2,
    /// Whether the run is round.
    pub round: bool,
}

/// How much larger than a run needs a hole may be and still be one made for that run (metres).
const OWN: f64 = 0.05;

/// The hole a sleeve or an opening makes, in project coordinates.
struct Hole {
    middle: DVec3,
    /// The way through it, and the two ways across.
    axis: DVec3,
    across: [DVec3; 2],
    /// Half its size across, and how far it goes.
    half: DVec2,
    thick: f64,
    round: bool,
}

impl Hole {
    /// That of `e`, when it is a sleeve or an opening with nothing in it.
    fn of(m: &Model, e: &Element) -> Option<Self> {
        let sleeve = e.cast_in.as_ref().filter(|c| c.kind == CastInKind::Sleeve);
        let void = e.void_form();
        if sleeve.is_none() && void.is_none() {
            return None;
        }
        let Shape::Point(p) = e.shape_in_project(&m.grid) else { return None };
        if let Some(c) = sleeve {
            let axis = c.axis.try_normalize()?;
            let u = axis.any_orthonormal_vector();
            return Some(Self { middle: p.at + axis * p.size.z / 2.0, axis, across: [u, axis.cross(u)], half: DVec2::splat(p.size.x / 2.0 - SLEEVE_WALL), thick: p.size.z, round: true });
        }
        let form = void?;
        let (sin, cos) = p.rotation.sin_cos();
        let (wide, deep, middle) = (DVec3::new(cos, sin, 0.0), DVec3::new(-sin, cos, 0.0), p.at + DVec3::Z * p.size.z / 2.0);
        Some(if form.lying {
            Self { middle, axis: DVec3::Z, across: [wide, deep], half: DVec2::new(p.size.x, p.size.y) / 2.0, thick: p.size.z, round: form.round }
        } else {
            Self { middle, axis: deep, across: [wide, DVec3::Z], half: DVec2::new(p.size.x, p.size.z) / 2.0, thick: p.size.y, round: form.round }
        })
    }

    /// Where the line from `from` along `dir` meets the plane `off` along the axis from the
    /// middle: how far along the line, and where across the hole. None along the plane.
    fn meet(&self, from: DVec3, dir: DVec3, off: f64) -> Option<(f64, DVec2)> {
        let lean = dir.dot(self.axis);
        if lean.abs() < LEAN {
            return None;
        }
        let along = ((self.middle - from).dot(self.axis) + off) / lean;
        let at = from + dir * along - self.middle;
        Some((along, DVec2::new(at.dot(self.across[0]), at.dot(self.across[1]))))
    }

    fn holds(&self, at: DVec2) -> bool {
        if self.round { at.length() <= self.half.x + 1e-4 } else { at.abs().cmple(self.half + 1e-4).all() }
    }

    /// Whether a run from `start` to `end` goes all the way through, by its middle.
    fn passed_by(&self, start: DVec3, end: DVec3) -> bool {
        let Some(dir) = (end - start).try_normalize() else { return false };
        let inside = |off: f64| self.meet(start, dir, off).is_some_and(|(along, _)| along >= -1e-6 && along <= start.distance(end) + 1e-6);
        inside(-self.thick / 2.0) && inside(self.thick / 2.0) && self.meet(start, dir, 0.0).is_some_and(|(_, at)| self.holds(at))
    }
}

/// Whether a run can go through `e`: a wall, a slab, or a system of framing or planks.
fn can_be_crossed(e: &Element) -> bool {
    // (a wall along an arc has no one face to go through)
    e.arc().is_none() && matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. } | PlanarForm::Slab { .. }, .. }) | Shape::System(_))
}

/// The outline of run `e` along `line`, with the insulation it has.
pub(crate) fn outline(e: &Element, line: &LinearDef) -> Result<Vec<DVec2>, Refusal> {
    let bare = line.profile.profile()?.outer().to_vec();
    Ok(match e.insulated() {
        Some(round) => crate::join::grown(&bare, round.thickness),
        None => bare,
    })
}

impl Model {
    /// Where run `id` goes through a wall or a floor from one face to the other, from its start
    /// on. Where there is an opening or a sleeve already it goes through nothing.
    pub fn crossings(&self, id: ElementId) -> Result<Vec<Crossing>, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let Shape::Linear(line) = e.shape_in_project(&self.grid) else { return Err(Refusal::NotLinear) };
        // (a hose goes from a run to an appliance, and not through a wall)
        if e.laid_as() == crate::Laid::Flexible {
            return Ok(Vec::new());
        }
        let (axes, length) = linear_axes(&line)?;
        let (from, dir) = (axes.origin, axes.z);
        let outer = &outline(e, &line)?[..];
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

    /// The sleeves and openings run `id` goes through that are too tight for it, as after it was
    /// moved or made larger: those made for it alone. One larger than it needs, or one another run
    /// goes through too, is left as it is.
    pub fn tight_rooms(&self, id: ElementId) -> Result<Vec<ElementId>, Refusal> {
        let e = self.get(id).ok_or(Refusal::Missing)?;
        let Shape::Linear(line) = e.shape_in_project(&self.grid) else { return Err(Refusal::NotLinear) };
        let axes = linear_axes(&line)?.0;
        let corners: Vec<DVec3> = outline(e, &line)?.iter().map(|p| axes.point(*p)).collect();
        let shared = |hole: &Hole| {
            self.iter().filter(|other| other.id != id && other.linear_kind().is_some_and(crate::LinearKind::is_service)).any(|other| match other.shape_in_project(&self.grid) {
                Shape::Linear(l) => hole.passed_by(l.start, l.end),
                _ => false,
            })
        };
        let mut tight = Vec::new();
        for room in self.iter() {
            let Some(hole) = Hole::of(self, room).filter(|h| h.passed_by(line.start, line.end)) else { continue };
            let ends = [-hole.thick / 2.0, hole.thick / 2.0];
            let met: Vec<DVec2> = corners.iter().flat_map(|c| ends.map(|off| hole.meet(*c, axes.z, off))).flatten().map(|(_, at)| at).collect();
            if met.iter().all(|at| hole.holds(*at)) {
                continue;
            }
            let (lo, hi) = met.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            let (needs, has) = (hi - lo, hole.half * 2.0);
            if (has.cmplt(needs).any() || has.cmple(needs + OWN).all()) && !shared(&hole) {
                tight.push(room.id);
            }
        }
        Ok(tight)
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
    use crate::{LinearRole, ProfileDef, SlabRole};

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
    fn a_sleeve_too_tight_for_its_run_is_known_and_one_for_more_runs_is_left() {
        let mut m = Model::default();
        wall(&mut m, [2.0, -4.0], [2.0, 4.0]);
        let size = |m: &mut Model, id: ElementId, y: f64, diameter: f64| {
            let line = LinearDef { start: DVec3::new(0.0, y, 1.0), end: DVec3::new(4.0, y, 1.0), profile: ProfileDef::Circle { diameter }, roll: 0.0, role: LinearRole::Pipe };
            let moved = m.get(id).unwrap().reshaped(&m.grid, Shape::Linear(line));
            m.edit_connected(vec![moved], &[]).unwrap();
        };
        let pipe = run(&mut m, [0.0, 0.0, 1.0], [4.0, 0.0, 1.0], ProfileDef::Circle { diameter: 0.1 });
        let c = m.crossings(pipe).unwrap()[0];
        let sleeve = m.add(m.sleeve_at(&c, 0.01)).unwrap();
        assert_eq!(m.tight_rooms(pipe), Ok(vec![]));
        // a little aside and a little larger it still goes through; further or larger it does not
        for (y, diameter, tight) in [(0.005, 0.1, false), (0.02, 0.1, true), (0.0, 0.118, false), (0.0, 0.16, true), (0.0, 0.05, false)] {
            size(&mut m, pipe, y, diameter);
            assert_eq!(m.tight_rooms(pipe).unwrap(), if tight { vec![sleeve] } else { vec![] }, "{y} {diameter}");
        }
        // wholly out of it, it is no longer its sleeve
        size(&mut m, pipe, 1.0, 0.1);
        assert_eq!(m.tight_rooms(pipe), Ok(vec![]));
        assert_eq!(m.crossings(pipe).unwrap().len(), 1);
        // two thin pipes in one sleeve: that one is too tight for one of them changes nothing
        size(&mut m, pipe, 0.0, 0.16);
        let other = run(&mut m, [0.0, 0.03, 1.0], [4.0, 0.03, 1.0], ProfileDef::Circle { diameter: 0.02 });
        assert_eq!((m.tight_rooms(pipe).unwrap(), m.tight_rooms(other).unwrap()), (vec![], vec![]));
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
