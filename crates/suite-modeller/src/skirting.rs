//! Skirting boards: laid along the foot of the walls of a room, mitred where two of them meet in a
//! corner and stopped at every opening that reaches the floor. They are linear elements of their
//! own (see [`bim_core::LinearKind::Skirting`]), so each is moved, changed or taken away by itself.

use crate::app::App;
use crate::ext::modeller::*;
use bim_core::{Element, ElementId, LinearData, LinearDef, LinearKind, ProfileDef, Shape};
use glam::{DVec2, DVec3};

/// A board shorter than this is not laid (metres).
const SHORT: f64 = 0.02;
/// An opening, a wall or a board this far beside what it is compared with still lies along it
/// (metres).
const BESIDE: f64 = 0.02;
/// Two ways differ less than this (the sine of their angle) and are one.
const ALONG: f64 = 0.02;

/// What stands along the foot of a wall: from one point to another, reaching so far to either side.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    a: DVec2,
    b: DVec2,
    reach: f64,
}

impl Stretch {
    /// The part of the line from `p` by `u` it lies along, in metres from `p`.
    fn on(&self, p: DVec2, u: DVec2) -> Option<(f64, f64)> {
        let own = (self.b - self.a).try_normalize()?;
        let beside = (self.a - p).perp_dot(u).abs();
        (own.perp_dot(u).abs() < ALONG && beside <= self.reach + BESIDE).then(|| {
            let (a, b) = ((self.a - p).dot(u), (self.b - p).dot(u));
            (a.min(b), a.max(b))
        })
    }
}

/// The lines of the boards along the sides `along` of a room (`ring`, anticlockwise), `half` a
/// board from the face of the wall: to the corner of the room, in the middle of the boards where
/// two meet, and not where one of `gaps` is.
fn boards(ring: &[DVec2], along: &[bool], gaps: &[Stretch], half: f64) -> Vec<(DVec2, DVec2)> {
    let n = ring.len();
    let way = |k: usize| (ring[(k + 1) % n] - ring[k % n]).normalize_or_zero();
    // where the boards along side `k` and along the one before it meet
    let corner = |k: usize| {
        let (before, after) = (way(k + n - 1), way(k));
        let turn = before.perp_dot(after);
        let (from, to) = (before.perp() * half, after.perp() * half);
        if turn.abs() < ALONG { ring[k % n] + to } else { ring[k % n] + from + before * ((to - from).perp_dot(after) / turn) }
    };
    let mut out = Vec::new();
    for k in (0..n).filter(|k| along[*k]) {
        let (p, u, long) = (ring[k], way(k), ring[k].distance(ring[(k + 1) % n]));
        if u == DVec2::ZERO {
            continue;
        }
        let from = if along[(k + n - 1) % n] { (corner(k) - p).dot(u) } else { 0.0 };
        let to = if along[(k + 1) % n] { (corner(k + 1) - p).dot(u) } else { long };
        let mut left = vec![(from, to)];
        for (a, b) in gaps.iter().filter_map(|g| g.on(p, u)) {
            left = left.into_iter().flat_map(|(from, to)| [(from, to.min(a)), (from.max(b), to)]).filter(|(from, to)| to - from > SHORT).collect();
        }
        let foot = p + u.perp() * half;
        out.extend(left.into_iter().filter(|(from, to)| to - from > SHORT).map(|(from, to)| (foot + u * from, foot + u * to)));
    }
    out
}

#[easy_ext::ext(SkirtingExt)]
pub impl App {
    /// The walls and the standing systems among what is selected.
    fn walls_selected(&self) -> Vec<ElementId> {
        let wall = |id: &ElementId| self.modeller.model.get(*id).is_some_and(|e| !matches!(e.shape, Shape::Point(_)) && crate::spaces::bound(&self.modeller.model.grid, e).is_some());
        self.selected_modelled().into_iter().filter(wall).collect()
    }

    /// Whether what is selected can be given skirting boards: a room, or walls.
    fn takes_skirting(&self) -> bool {
        self.selected_space().is_some() || !self.walls_selected().is_empty()
    }

    /// Lays skirting boards in the room selected, or along the walls selected in every room they
    /// stand in: one step to take back. Where there is one already, none is laid.
    fn lay_skirting(&mut self) {
        let library = &self.library;
        let profile = library
            .linear_types
            .iter()
            .find(|t| t.role == bim_library::LinearRole::Skirting)
            .and_then(|t| Some(ProfileDef::Catalogue { designation: library.linear_name(&t.id, bim_library::Lang::En)?, shape: t.profile.clone() }))
            .unwrap_or(ProfileDef::Rectangle { width: 0.012, height: 0.07 });
        let Ok(section) = profile.profile() else { return };
        let (lo, hi) = section.outer().iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
        let (half, tall) = ((hi.x - lo.x) / 2.0, hi.y - lo.y);
        let model = &self.modeller.model;
        let spaces = self.spaces();
        let one = self.selected_space();
        let walls: Vec<Stretch> = self
            .walls_selected()
            .into_iter()
            .filter_map(|id| crate::spaces::bound(&model.grid, model.get(id)?))
            .map(|(w, _)| Stretch { a: w.a, b: w.b, reach: w.reach })
            .collect();
        let mut made = Vec::new();
        for space in spaces.iter().enumerate().filter(|(k, _)| one.is_none_or(|one| *k == one)).map(|(_, s)| s) {
            let ring = &space.outline;
            let along: Vec<bool> = (0..ring.len())
                .map(|k| {
                    let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
                    let Some(u) = (q - p).try_normalize() else { return false };
                    one.is_some() || walls.iter().filter_map(|w| w.on(p, u)).any(|(a, b)| b.min(p.distance(q)) - a.max(0.0) > SHORT)
                })
                .collect();
            if !along.contains(&true) {
                continue;
            }
            let gaps = gaps(model, space.z, tall);
            for (a, b) in boards(ring, &along, &gaps, half) {
                let z = space.z - lo.y;
                let shape = Shape::Linear(LinearDef { start: a.extend(z), end: b.extend(z), profile: profile.clone(), roll: 0.0, role: Default::default() });
                made.push((space.level.clone(), shape));
            }
        }
        if made.is_empty() {
            return;
        }
        let word = crate::app::generated_language().text("Plint", "Skirting board");
        let mut ids = Vec::new();
        self.modeller.refusal = None;
        for (level, shape) in made {
            let mut e = Element::in_project(&self.modeller.model.grid, word, level, shape);
            e.kind_data = LinearData::Skirting;
            e.phase.made = self.phase_drawn_in();
            e.name = self.modeller.model.free_name(word, ids.len() + 1);
            match self.modeller.model.add(e) {
                Ok(id) => ids.push(id),
                Err(why) => self.modeller.refusal = Some(why),
            }
        }
        self.joins_follow(&ids);
        self.show_modelled();
        self.select_modelled_all(&ids);
    }
}

/// Where no board goes on a floor at height `z`: the openings lower than a board is `tall`, and
/// the boards there are.
fn gaps(model: &bim_core::Model, z: f64, tall: f64) -> Vec<Stretch> {
    let low = |foot: f64, height: f64| foot < z + tall - SHORT && foot + height > z + SHORT;
    let mut out = Vec::new();
    for e in model.iter() {
        if e.linear_kind() == Some(LinearKind::Skirting) {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { continue };
            if (l.start.z - z).abs() < tall && l.start.truncate().distance(l.end.truncate()) > SHORT {
                out.push(Stretch { a: l.start.truncate(), b: l.end.truncate(), reach: BESIDE });
            }
            continue;
        }
        let Some((wall, base)) = crate::spaces::bound(&model.grid, e) else { continue };
        if let Shape::Point(p) = &e.shape {
            if low(base, p.size.z) {
                out.push(Stretch { a: wall.a, b: wall.b, reach: wall.reach });
            }
            continue;
        }
        let Some(u) = (wall.b - wall.a).try_normalize() else { continue };
        let open = model.openings_of(e.id).into_iter().filter(|o| low(base + o.sill, o.height));
        out.extend(open.map(|o| Stretch { a: wall.a + u * o.along, b: wall.a + u * (o.along + o.width), reach: wall.reach }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: [DVec2; 4] = [DVec2::ZERO, DVec2::new(4.0, 0.0), DVec2::new(4.0, 3.0), DVec2::new(0.0, 3.0)];

    fn near(a: DVec2, b: [f64; 2]) -> bool {
        a.distance(DVec2::from(b)) < 1e-9
    }

    #[test]
    fn boards_meet_in_the_corners_and_stop_at_a_door() {
        let door = Stretch { a: DVec2::new(1.0, -0.1), b: DVec2::new(1.9, -0.1), reach: 0.1 };
        let all = boards(&ROOM, &[true; 4], &[door], 0.01);
        assert_eq!(all.len(), 5);
        assert!(near(all[0].0, [0.01, 0.01]) && near(all[0].1, [1.0, 0.01]), "{all:?}");
        assert!(near(all[1].0, [1.9, 0.01]) && near(all[1].1, [3.99, 0.01]), "{all:?}");
        // the next begins where this one ends, and the last ends where the first begins
        assert!(near(all[2].0, [3.99, 0.01]) && near(all[4].1, [0.01, 0.01]), "{all:?}");
    }

    #[test]
    fn along_one_wall_a_board_goes_to_the_walls_beside_it() {
        let one = boards(&ROOM, &[true, false, false, false], &[], 0.01);
        assert!(one.len() == 1 && near(one[0].0, [0.0, 0.01]) && near(one[0].1, [4.0, 0.01]), "{one:?}");
        // a door in the wall across the room is no matter
        let far = Stretch { a: DVec2::new(1.0, 3.1), b: DVec2::new(1.9, 3.1), reach: 0.1 };
        assert_eq!(boards(&ROOM, &[true, false, false, false], &[far], 0.01), one);
    }

    #[test]
    fn a_corner_that_comes_into_the_room_is_gone_round() {
        let ring = [[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [2.0, 1.0], [2.0, 3.0], [0.0, 3.0]].map(DVec2::from);
        let all = boards(&ring, &[true; 6], &[], 0.01);
        assert_eq!(all.len(), 6);
        assert!(all.iter().zip(all.iter().cycle().skip(1)).all(|(a, b)| a.1.distance(b.0) < 1e-9), "{all:?}");
        assert!(near(all[2].1, [1.99, 0.99]), "{all:?}");
    }
}
