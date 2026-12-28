//! The rooms kept as the model changes: what closes them in is divided into groups that lie apart,
//! and a change searches the groups it reaches again. The rooms of the others stay as they are.

use super::{bound, middle, regions, Bound, REACH, SAME};
use crate::app::kinds::modeller::spaces::{ClosedIn, Group, Regions, Storey};
use bim_core::ElementId;
use glam::DVec2;
use std::collections::BTreeMap;

/// How many boxes are laid beside each other at most, to find the groups a change reaches: past
/// that every group is taken.
const MOST: usize = 1 << 22;

/// What lies less than this above the floor of a room is on its floor, and not over it (metres).
const LOWEST: f64 = 1.0;

/// A box in plan: its lowest and its highest corner.
type Extent = (DVec2, DVec2);

/// As far as `wall` has to do with others: the ends of these are drawn to its axis from there,
/// and points a little further apart are still one.
fn extent(wall: &Bound) -> Extent {
    let margin = wall.reach + REACH + 20.0 * SAME;
    (wall.a.min(wall.b) - margin, wall.a.max(wall.b) + margin)
}

fn touch(a: Extent, b: Extent) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

fn around(a: Extent, b: Extent) -> Extent {
    (a.0.min(b.0), a.1.max(b.1))
}

/// `walls` in groups whose boxes lie apart, so none lies in a room of another and each is
/// searched by itself; the walls of a group in the order of their ids.
fn apart(walls: impl Iterator<Item = (ElementId, Bound)>) -> Vec<(Extent, Vec<ElementId>)> {
    let mut groups: Vec<(Extent, Vec<ElementId>)> = walls.map(|(id, wall)| (extent(&wall), vec![id])).collect();
    loop {
        let before = groups.len();
        groups.sort_by(|a, b| a.0 .0.x.total_cmp(&b.0 .0.x));
        // from left to right: a group is closed when the next begins past it
        let (mut closed, mut open): (Vec<(Extent, Vec<ElementId>)>, Vec<(Extent, Vec<ElementId>)>) = Default::default();
        for mut group in groups {
            closed.extend(open.extract_if(.., |o| o.0 .1.x < group.0 .0.x));
            while let Some(k) = open.iter().position(|o| touch(o.0, group.0)) {
                let (reach, mut more) = open.swap_remove(k);
                if more.len() > group.1.len() {
                    std::mem::swap(&mut more, &mut group.1);
                }
                group.1.append(&mut more);
                group.0 = around(group.0, reach);
            }
            open.push(group);
        }
        closed.append(&mut open);
        groups = closed;
        // (two put together may reach one that was closed)
        if groups.len() == before {
            break;
        }
    }
    for (_, walls) in &mut groups {
        walls.sort_unstable();
    }
    groups
}

/// Puts `changes` in: what closes a room in and the height of its foot, none for what went.
/// How many walls were searched again for it.
fn change(storey: &mut Storey, changes: Vec<(ElementId, Option<(Bound, f64)>)>) -> usize {
    let mut reached: Vec<Extent> = Vec::new();
    let mut again: Vec<ElementId> = Vec::new();
    for (id, now) in changes {
        let was = match now {
            Some(now) => storey.walls.insert(id, now),
            None => storey.walls.remove(&id),
        };
        let (was, now) = (was.map(|w| w.0), now.map(|w| w.0));
        if was != now {
            reached.extend(was.iter().chain(&now).map(extent));
            again.extend(now.map(|_| id));
        }
    }
    let mut found = Vec::new();
    while let Some(whole) = reached.iter().copied().reduce(around) {
        let every = reached.len().saturating_mul(storey.groups.len()) > MOST;
        let taken: Vec<Group> = storey.groups.extract_if(.., |g| every || touch(whole, g.extent) && reached.iter().any(|r| touch(*r, g.extent))).collect();
        if taken.is_empty() && !found.is_empty() {
            break;
        }
        again.extend(taken.into_iter().flat_map(|g| g.walls));
        again.retain(|id| storey.walls.contains_key(id));
        again.sort_unstable();
        again.dedup();
        // what they make together may reach a group that the change did not
        found = apart(again.iter().map(|id| (*id, storey.walls[id].0)));
        reached = found.iter().map(|(extent, _)| *extent).collect();
    }
    storey.groups.extend(found.into_iter().map(|(extent, walls)| {
        // (two walls close nothing in)
        let regions = if walls.len() < 3 { Vec::new() } else { regions(&walls.iter().map(|id| storey.walls[id].0).collect::<Vec<_>>()) };
        Group { extent, walls, regions }
    }));
    again.len()
}

/// The rooms of `storey`, from the south-west.
fn rooms(storey: &Storey) -> Vec<Vec<DVec2>> {
    let mut found: Vec<Vec<DVec2>> = storey.groups.iter().flat_map(|g| &g.regions).cloned().collect();
    found.sort_by(|a, b| {
        let (p, q) = (middle(a), middle(b));
        p.y.total_cmp(&q.y).then(p.x.total_cmp(&q.x))
    });
    found
}

/// Brings `kept` to `model`.
pub(super) fn follow(kept: &mut ClosedIn, model: &bim_core::Model) {
    let grid = model.grid;
    if kept.of.as_ref().is_some_and(|before| before.grid != grid) {
        *kept = ClosedIn::default();
    }
    let before = kept.of.replace(model.clone()).unwrap_or_default();
    let mut changes: BTreeMap<Option<String>, Vec<(ElementId, Option<(Bound, f64)>)>> = BTreeMap::new();
    // (what lies says how high it is free over a room)
    let mut lid = false;
    for (now, was) in model.differing(&before) {
        lid |= [now, was].into_iter().flatten().any(lies);
        let closes = |e: Option<&bim_core::Element>| e.and_then(|e| Some((e.id, e.level.clone(), bound(&grid, e)?)));
        let (now, was) = (closes(now), closes(was));
        if now == was {
            continue;
        }
        if let Some((id, level, _)) = was.filter(|(_, level, _)| now.as_ref().is_none_or(|now| now.1 != *level)) {
            changes.entry(level).or_default().push((id, None));
        }
        if let Some((id, level, wall)) = now {
            changes.entry(level).or_default().push((id, Some(wall)));
        }
    }
    if changes.is_empty() {
        if lid {
            kept.free = free(model, &kept.regions);
        }
        return;
    }
    for (level, changes) in changes {
        change(kept.levels.entry(level).or_default(), changes);
    }
    kept.levels.retain(|_, storey| !storey.walls.is_empty());
    // the levels in the order their first walls were made
    let mut levels: Vec<_> = kept.levels.iter().filter_map(|(level, storey)| Some((storey.walls.first_key_value()?, level, storey))).collect();
    levels.sort_by_key(|((id, _), ..)| **id);
    kept.regions = levels.into_iter().map(|((_, (_, foot)), level, storey)| (level.clone(), *foot, rooms(storey))).collect();
    kept.free = free(model, &kept.regions);
}

/// Whether `e` may lie over a room: a slab, or a system that is laid.
fn lies(e: &bim_core::Element) -> bool {
    match &e.shape {
        bim_core::Shape::Planar(p) => matches!(p.form, bim_core::element::PlanarForm::Slab { .. }),
        bim_core::Shape::System(s) => s.lies(),
        _ => false,
    }
}

/// How high it is free over the middle of each of the `regions`, from its floor.
fn free(model: &bim_core::Model, regions: &[Regions]) -> Vec<Vec<Option<f64>>> {
    let over = |outline: &[DVec2], z: f64| Some(model.free_over(super::balance(outline).extend(z), LOWEST)? - z);
    regions.iter().map(|(_, z, found)| found.iter().map(|outline| over(outline, *z)).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(a: (f64, f64), b: (f64, f64)) -> Bound {
        Bound { a: a.into(), b: b.into(), half: 0.1, reach: 0.1 }
    }

    /// The four walls of a house of `w` by `d` with its corner at (x, y), from id `first` on.
    fn house(first: u64, x: f64, y: f64, w: f64, d: f64) -> Vec<(ElementId, Option<(Bound, f64)>)> {
        let corners = [(x, y), (x + w, y), (x + w, y + d), (x, y + d)];
        (0..4).map(|k| (ElementId(first + k as u64), Some((wall(corners[k], corners[(k + 1) % 4]), 0.0)))).collect()
    }

    fn anew(storey: &Storey) -> Vec<Vec<DVec2>> {
        let all: Vec<Bound> = storey.walls.values().map(|w| w.0).collect();
        let mut found = regions(&all);
        found.sort_by(|a, b| {
            let (p, q) = (middle(a), middle(b));
            p.y.total_cmp(&q.y).then(p.x.total_cmp(&q.x))
        });
        found
    }

    #[test]
    fn a_wall_moved_searches_its_own_house_again_and_not_the_street() {
        let mut storey = Storey::default();
        let all = (0..400u64).flat_map(|k| house(k * 4, (k % 20) as f64 * 9.0, (k / 20) as f64 * 9.0, 6.0, 5.0)).collect();
        assert_eq!(change(&mut storey, all), 1600);
        assert_eq!((storey.groups.len(), rooms(&storey).len()), (400, 400));
        let moved = |by: f64| vec![(ElementId(840), Some((wall((90.0, 90.0 + by), (96.0, 90.0 + by)), 0.0)))];
        assert_eq!(change(&mut storey, moved(-1.0)), 4);
        assert_eq!(rooms(&storey).len(), 399);
        assert_eq!(change(&mut storey, moved(0.0)), 4);
        assert_eq!(rooms(&storey), anew(&storey));
        // two walls between two houses make them one, with a room between them
        let between = vec![(ElementId(5000), Some((wall((96.0, 90.0), (99.0, 90.0)), 0.0))), (ElementId(5001), Some((wall((96.0, 95.0), (99.0, 95.0)), 0.0)))];
        assert_eq!(change(&mut storey, between), 10);
        assert_eq!((storey.groups.len(), rooms(&storey).len()), (399, 401));
        assert_eq!(rooms(&storey), anew(&storey));
        assert_eq!(change(&mut storey, vec![(ElementId(5000), None)]), 9);
        assert_eq!(rooms(&storey).len(), 400);
        // nothing of it changed: nothing is searched
        assert_eq!(change(&mut storey, moved(0.0)), 0);
    }

    #[test]
    fn a_leaf_that_stands_free_in_another_is_searched_with_it() {
        // a cavity is no room, a gallery round a core is one; neither touches what it lies around
        // (what lies between is measured from the axis of the leaf within: 0.2 m and 2.9 m here)
        let mut storey = Storey::default();
        change(&mut storey, house(0, 0.0, 0.0, 10.0, 8.0));
        for (margin, count) in [(0.3, 1), (3.0, 2)] {
            assert_eq!(change(&mut storey, house(4, margin, margin, 10.0 - 2.0 * margin, 8.0 - 2.0 * margin)), 8);
            assert_eq!(rooms(&storey), anew(&storey));
            assert_eq!(rooms(&storey).len(), count, "{margin}");
        }
    }

    #[test]
    fn any_series_of_changes_keeps_the_rooms_searching_all_walls_finds() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut lot = move |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let (mut rooms_found, mut apart_found, mut searched, mut there) = (0, 0, 0, 0);
        for round in 0..30 {
            let mut storey = Storey::default();
            let far = [9, 14, 24][round % 3];
            for _ in 0..60 {
                let changes: Vec<(ElementId, Option<(Bound, f64)>)> = (0..1 + lot(6)).map(|_| {
                    let id = ElementId(lot(70));
                    let mut at = || lot(far) as f64 + [0.0, 0.0, 0.0, 0.004, 0.09, -0.11][lot(6) as usize];
                    let a = DVec2::new(at(), at());
                    let long = 1.0 + at() % 5.0;
                    let b = a + [DVec2::X, DVec2::Y, DVec2::new(0.6, 0.8)][[0, 0, 0, 1, 1, 1, 2][lot(7) as usize]] * long;
                    let half = [0.05, 0.1, 0.15][lot(3) as usize];
                    (id, (lot(5) > 0).then_some((Bound { a, b, half, reach: half + [0.0, 0.2][lot(2) as usize] }, 0.0)))
                }).collect();
                searched += change(&mut storey, changes);
                there += storey.walls.len();
                let now = rooms(&storey);
                assert_eq!(now, anew(&storey), "round {round}");
                assert_eq!(storey.groups.iter().map(|g| g.walls.len()).sum::<usize>(), storey.walls.len());
                rooms_found += now.len();
                apart_found += storey.groups.len();
            }
        }
        assert!(rooms_found > 300 && apart_found > 3600 && searched < there, "{rooms_found} {apart_found} {searched} of {there}");
    }
}
