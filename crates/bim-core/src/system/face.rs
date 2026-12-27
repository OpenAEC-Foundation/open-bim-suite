//! A standing element given another face: longer, shorter, higher or lower, or begun elsewhere.
//!
//! What lies in the face is measured from where it begins and from its foot, so it is measured
//! anew when either moves: an opening, a line of its own grid and a joint stay where they stand,
//! and its outline goes with the edge that was moved.

use super::SystemDef;
use crate::element::{Opening, OwnGrid};
use crate::LINEAR_TOLERANCE;
use glam::DVec2;

/// Points of an outline this close to an edge of the face lie on it (metres).
const ON_EDGE: f64 = 1e-6;

impl Opening {
    /// This opening on a face that begins at `from` of the one it was in (along its line, and
    /// up): it stays where it stands. One that stands on the foot of the face, or that the foot
    /// is raised past, stands on the new foot and keeps its head.
    pub fn on_face(mut self, from: DVec2) -> Self {
        self.along -= from.x;
        let head = self.sill + self.height - from.y;
        let sill = if self.sill <= ON_EDGE { 0.0 } else { (self.sill - from.y).max(0.0) };
        if from.y != 0.0 {
            (self.sill, self.height) = (sill, head - sill);
        }
        self
    }
}

impl SystemDef {
    /// This standing system from `start` to `end`, from `base` up `height`. Moved as a whole
    /// everything in its face goes along. With one end moved, or its foot or its head, its
    /// openings and the lines of its own grid stay where they stand; the corners of its outline
    /// on that edge go with it, a slope along its head as it is.
    pub fn on_face(&self, start: DVec2, end: DVec2, base: f64, height: f64) -> Self {
        let mut s = self.clone();
        (s.start, s.end, s.base, s.height) = (start, end, base, height);
        let Some(dir) = (self.end - self.start).try_normalize().filter(|_| !self.lies()) else { return s };
        let along = if ((start - self.start) - (end - self.end)).length() < 1e-9 { 0.0 } else { (start - self.start).dot(dir) };
        let up = if (height - self.height).abs() < 1e-9 { 0.0 } else { base - self.base };
        let from = DVec2::new(along, up);
        let (was, now) = (DVec2::new(self.start.distance(self.end), self.height), DVec2::new(start.distance(end), height));
        if from == DVec2::ZERO && (was - now).abs().max_element() < 1e-9 {
            return s;
        }
        for o in s.openings.iter_mut() {
            *o = o.on_face(from);
        }
        s.breaks = self.breaks.iter().map(|b| b - from.x).filter(|b| *b > 0.0 && *b < now.x).collect();
        s.grid = self.grid.as_ref().map(|own: &OwnGrid| own.on_face(from, now, self.member.x + LINEAR_TOLERANCE * 2.0));
        s.outline = outline(&self.outline, from, was, now);
        s
    }
}

/// How high `ring` reaches at `x`; none beside it.
fn reach(ring: &[DVec2], x: f64) -> Option<f64> {
    (0..ring.len())
        .filter_map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let t = (x - a.x) / (b.x - a.x);
            (a.x != b.x && (0.0..=1.0).contains(&t)).then(|| a.y + (b.y - a.y) * t)
        })
        .reduce(f64::max)
}

/// The outline `ring` of a face of size `was` on one of size `now` that begins at `from` of it.
fn outline(ring: &[DVec2], from: DVec2, was: DVec2, now: DVec2) -> Vec<DVec2> {
    // a corner of the head has nothing of the outline over it, just left or just right of it
    let heads = |p: &DVec2| [-1e-5, 1e-5].iter().any(|d| reach(ring, p.x + d).is_some_and(|top| p.y >= top - 1e-3));
    let mut made: Vec<DVec2> = Vec::with_capacity(ring.len());
    for p in ring {
        let x = if p.x.abs() <= ON_EDGE {
            0.0
        } else if (p.x - was.x).abs() <= ON_EDGE {
            now.x
        } else {
            (p.x - from.x).clamp(0.0, now.x)
        };
        let y = if heads(p) {
            (now.y - (was.y - p.y)).max(0.0)
        } else if p.y.abs() <= ON_EDGE {
            0.0
        } else {
            (p.y - from.y).clamp(0.0, now.y)
        };
        let q = DVec2::new(x, y);
        if made.last().is_none_or(|last| last.distance(q) > ON_EDGE) {
            made.push(q);
        }
    }
    while made.len() > 1 && made[0].distance(made[made.len() - 1]) <= ON_EDGE {
        made.pop();
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::parts;

    fn p(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    /// A curtain wall of 6 by 3 m, its head sloping up to the middle, with lines of its own.
    fn gable() -> SystemDef {
        SystemDef {
            start: DVec2::ZERO, end: p(6.0, 0.0), base: 0.0, height: 3.0, spacing: p(1.5, 1.5), member: p(0.05, 0.15), panel: 0.02, system_type: None,
            openings: Vec::new(), breaks: Vec::new(), outline: vec![p(0.0, 0.0), p(6.0, 0.0), p(6.0, 2.0), p(3.0, 3.0), p(0.0, 2.0)],
            grid: Some(OwnGrid { along: vec![1.0, 3.0, 5.0], up: vec![1.0], ..Default::default() }), division: None, pitch: 0.0,
        }
    }

    fn near(a: &[DVec2], b: &[DVec2]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-9)
    }

    #[test]
    fn a_head_raised_takes_its_slope_along_and_a_foot_moved_leaves_the_head() {
        let s = gable();
        let higher = s.on_face(s.start, s.end, 0.0, 3.5);
        assert!(near(&higher.outline, &[p(0.0, 0.0), p(6.0, 0.0), p(6.0, 2.5), p(3.0, 3.5), p(0.0, 2.5)]), "{:?}", higher.outline);
        assert_eq!(higher.grid, s.grid, "its lines stay where they stand");
        parts(&higher).unwrap();
        // the foot half a metre up: the head stands where it stood, and so does the level line
        let lifted = s.on_face(s.start, s.end, 0.5, 2.5);
        assert!(near(&lifted.outline, &[p(0.0, 0.0), p(6.0, 0.0), p(6.0, 1.5), p(3.0, 2.5), p(0.0, 1.5)]), "{:?}", lifted.outline);
        assert_eq!(lifted.grid.as_ref().unwrap().up, [0.5]);
        parts(&lifted).unwrap();
        // the notch of a door in its foot is no head: it stays as high as it was
        let mut door = s.clone();
        door.outline = vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 2.1), p(2.0, 2.1), p(2.0, 0.0), p(6.0, 0.0), p(6.0, 3.0), p(0.0, 3.0)];
        let higher = door.on_face(s.start, s.end, 0.0, 4.0).outline;
        assert!(near(&higher, &[p(0.0, 0.0), p(1.0, 0.0), p(1.0, 2.1), p(2.0, 2.1), p(2.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)]), "{higher:?}");
    }

    #[test]
    fn an_end_moved_takes_its_edge_along_and_a_whole_move_takes_all() {
        let s = gable();
        let longer = s.on_face(p(-1.0, 0.0), s.end, 0.0, 3.0);
        assert!(near(&longer.outline, &[p(0.0, 0.0), p(7.0, 0.0), p(7.0, 2.0), p(4.0, 3.0), p(0.0, 2.0)]), "{:?}", longer.outline);
        assert_eq!(longer.grid.as_ref().unwrap().along, [2.0, 4.0, 6.0]);
        parts(&longer).unwrap();
        let shorter = s.on_face(s.start, p(4.0, 0.0), 0.0, 3.0);
        assert!(near(&shorter.outline, &[p(0.0, 0.0), p(4.0, 0.0), p(4.0, 2.0), p(3.0, 3.0), p(0.0, 2.0)]), "{:?}", shorter.outline);
        assert_eq!(shorter.grid.as_ref().unwrap().along, [1.0, 3.0]);
        parts(&shorter).unwrap();
        // moved along itself, up, and turned: nothing in its face changes
        for (start, end, base) in [(p(2.0, 0.0), p(8.0, 0.0), 0.0), (s.start, s.end, 1.0), (s.start, p(0.0, 6.0), 0.0)] {
            let moved = s.on_face(start, end, base, 3.0);
            assert_eq!((moved.outline, moved.grid), (s.outline.clone(), s.grid.clone()));
        }
    }

    #[test]
    fn an_opening_stays_where_it_stands_and_a_door_stays_on_the_foot() {
        let of = |along, sill, height| Opening { along, sill, width: 1.0, height, framing: None };
        assert_eq!(of(2.0, 1.0, 1.0).on_face(p(0.5, 0.25)), of(1.5, 0.75, 1.0));
        assert_eq!(of(2.0, 0.0, 2.0).on_face(p(0.0, 0.5)), of(2.0, 0.0, 1.5));
        assert_eq!(of(2.0, 0.0, 2.0).on_face(p(0.0, -0.5)), of(2.0, 0.0, 2.5));
        assert_eq!(of(2.0, 0.25, 1.0).on_face(p(0.0, 0.5)), of(2.0, 0.0, 0.75));
    }
}
