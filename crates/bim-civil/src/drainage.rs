//! Where rain runs over a surface: the way down from every point, how much ground drains
//! through it, and where the water stays standing.
//!
//! The surface is filled from its outer edge inwards, lowest first: a hollow fills until it
//! runs over its lowest rim. What the filling adds is the water that stays. From every point the
//! water then takes the steepest way down over the filled surface, so it ends at the outer edge.
//! Nothing soaks away and nothing is drained: it is the ground alone.

use crate::tin::Tin;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// How water runs over a surface; every list is by the index of its points.
#[derive(Debug, Clone, Default)]
pub struct Drainage {
    /// The point the water goes to; `None` where it leaves the surface.
    pub to: Vec<Option<u32>>,
    /// The ground that drains through the point, its own included, seen from above (m²).
    pub area: Vec<f64>,
    /// The height of the water once every hollow is full: that of the ground where none stands.
    pub water: Vec<f64>,
}

/// A way water takes: from where enough ground drains through it to where it joins another or
/// leaves the surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub points: Vec<[f64; 3]>,
    /// The ground that drains through its end (m²).
    pub area: f64,
}

/// Water that stays in a hollow of the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct Pool {
    /// Its deepest place, on the ground.
    pub at: [f64; 3],
    /// The height at which it runs over.
    pub level: f64,
    /// The triangles of the surface it lies on.
    pub triangles: Vec<u32>,
    /// The water it holds (m³).
    pub volume: f64,
}

impl Pool {
    pub fn depth(&self) -> f64 {
        self.level - self.at[2]
    }
}

/// A height that sorts, whatever it holds.
#[derive(PartialEq)]
struct Height(f64);

impl Eq for Height {}

impl PartialOrd for Height {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Height {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Drainage {
    pub fn of(tin: &Tin) -> Self {
        let n = tin.points.len();
        let mut near: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut area = vec![0.0; n];
        let mut used: HashMap<(u32, u32), u32> = HashMap::new();
        for t in &tin.triangles {
            let [a, b, c] = t.map(|i| tin.points[i as usize]);
            let third = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 6.0;
            for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                area[i as usize] += third;
                *used.entry((i.min(j), i.max(j))).or_default() += 1;
            }
        }
        for (i, j) in used.keys() {
            near[*i as usize].push(*j);
            near[*j as usize].push(*i);
        }
        // the same surface gives the same ways, whatever order a table is read in
        near.iter_mut().for_each(|n| n.sort_unstable());

        let mut water = vec![f64::NAN; n];
        let mut from: Vec<Option<u32>> = vec![None; n];
        let mut queue = BinaryHeap::new();
        let mut rim: Vec<u32> = used.iter().filter(|(_, count)| **count == 1).flat_map(|((i, j), _)| [*i, *j]).collect();
        rim.sort_unstable();
        rim.dedup();
        for i in &rim {
            water[*i as usize] = tin.points[*i as usize][2];
            queue.push(Reverse((Height(water[*i as usize]), *i)));
        }
        let mut order = Vec::with_capacity(n);
        while let Some(Reverse((Height(level), i))) = queue.pop() {
            order.push(i);
            for j in &near[i as usize] {
                if water[*j as usize].is_nan() {
                    water[*j as usize] = tin.points[*j as usize][2].max(level);
                    from[*j as usize] = Some(i);
                    queue.push(Reverse((Height(water[*j as usize]), *j)));
                }
            }
        }
        // the steepest way down; over standing water, back the way it was filled
        let steepest = |i: usize| {
            let p = tin.points[i];
            near[i]
                .iter()
                .map(|j| {
                    let q = tin.points[*j as usize];
                    (*j, (water[i] - water[*j as usize]) / (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9))
                })
                .filter(|(_, fall)| *fall > 0.0)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(j, _)| j)
        };
        let mut on_rim = vec![false; n];
        rim.iter().for_each(|i| on_rim[*i as usize] = true);
        let to: Vec<Option<u32>> = (0..n).map(|i| steepest(i).or(from[i].filter(|_| !on_rim[i]))).collect();
        // every point goes to one that was filled before it
        for i in order.iter().rev() {
            if let Some(j) = to[*i as usize] {
                area[j as usize] += area[*i as usize];
            }
        }
        // a point no triangle uses has no water
        for (w, p) in water.iter_mut().zip(&tin.points) {
            if w.is_nan() {
                *w = p[2];
            }
        }
        Drainage { to, area, water }
    }

    /// The ways through which at least `least` square metres of ground drain, the largest first.
    pub fn streams(&self, tin: &Tin, least: f64) -> Vec<Stream> {
        let runs = |i: usize| self.area[i] >= least;
        // at a meeting the largest runs on, the others end there
        let mut feeds: Vec<Option<u32>> = vec![None; self.to.len()];
        for (i, to) in self.to.iter().enumerate().filter(|(i, _)| runs(*i)) {
            if let Some(j) = to {
                let main = &mut feeds[*j as usize];
                if main.is_none_or(|k| self.area[i] > self.area[k as usize]) {
                    *main = Some(i as u32);
                }
            }
        }
        let place = |i: usize| [tin.points[i][0], tin.points[i][1], self.water[i]];
        let mut streams: Vec<Stream> = (0..self.to.len())
            .filter(|i| runs(*i) && feeds[*i].is_none())
            .filter_map(|start| {
                let (mut points, mut at, mut area) = (vec![place(start)], start, self.area[start]);
                while let Some(next) = self.to[at].map(|j| j as usize) {
                    points.push(place(next));
                    if feeds[next] != Some(at as u32) {
                        break;
                    }
                    (at, area) = (next, self.area[next]);
                }
                (points.len() > 1).then_some(Stream { points, area })
            })
            .collect();
        streams.sort_by(|a, b| b.area.total_cmp(&a.area));
        streams
    }

    /// The hollows where water stays at least `least` metres deep, the largest first.
    pub fn pools(&self, tin: &Tin, least: f64) -> Vec<Pool> {
        let depth = |i: u32| self.water[i as usize] - tin.points[i as usize][2];
        let wet: Vec<u32> = (0..tin.triangles.len() as u32).filter(|t| tin.triangles[*t as usize].iter().any(|i| depth(*i) > 1e-9)).collect();
        // triangles that share a point under water lie in one pool
        let mut on: HashMap<u32, Vec<u32>> = HashMap::new();
        for t in &wet {
            for i in tin.triangles[*t as usize].iter().filter(|i| depth(**i) > 1e-9) {
                on.entry(*i).or_default().push(*t);
            }
        }
        let mut done = vec![false; tin.triangles.len()];
        let mut pools = Vec::new();
        for first in &wet {
            if std::mem::replace(&mut done[*first as usize], true) {
                continue;
            }
            let (mut triangles, mut k) = (vec![*first], 0);
            while k < triangles.len() {
                for i in tin.triangles[triangles[k] as usize].iter().filter(|i| depth(**i) > 1e-9) {
                    for t in &on[i] {
                        if !std::mem::replace(&mut done[*t as usize], true) {
                            triangles.push(*t);
                        }
                    }
                }
                k += 1;
            }
            let deepest = triangles.iter().flat_map(|t| tin.triangles[*t as usize]).max_by(|a, b| depth(*a).total_cmp(&depth(*b)));
            let Some(deepest) = deepest.filter(|i| depth(*i) >= least) else { continue };
            let level = self.water[deepest as usize];
            let volume = triangles.iter().map(|t| under(tin.triangles[*t as usize].map(|i| tin.points[i as usize]), level)).sum();
            triangles.sort_unstable();
            pools.push(Pool { at: tin.points[deepest as usize], level, triangles, volume });
        }
        pools.sort_by(|a, b| b.volume.total_cmp(&a.volume));
        pools
    }
}

/// The part of a triangle that lies under `level`, as a polygon.
pub fn under_water(corners: [[f64; 3]; 3], level: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(4);
    for k in 0..3 {
        let (p, q) = (corners[k], corners[(k + 1) % 3]);
        if p[2] <= level {
            out.push(p);
        }
        if (p[2] < level && q[2] > level) || (p[2] > level && q[2] < level) {
            let t = (level - p[2]) / (q[2] - p[2]);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1]), level]);
        }
    }
    out
}

/// The water over a triangle up to `level` (m³).
fn under(corners: [[f64; 3]; 3], level: f64) -> f64 {
    let wet = under_water(corners, level);
    (1..wet.len().saturating_sub(1))
        .map(|k| {
            let (a, b, c) = (wet[0], wet[k], wet[k + 1]);
            let plan = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            plan * (level - (a[2] + b[2] + c[2]) / 3.0)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 11 by 11 points a metre apart, with the height `z` gives.
    fn ground(z: impl Fn(f64, f64) -> f64) -> Tin {
        let heights: Vec<f32> = (0..121).map(|k| z((k % 11) as f64, (k / 11) as f64) as f32).collect();
        Tin::from_grid(11, 11, &heights, |c, r| [c as f64, r as f64])
    }

    #[test]
    fn all_rain_on_a_slope_leaves_at_its_foot() {
        let tin = ground(|x, _| x * 0.1);
        let runs = Drainage::of(&tin);
        let left: f64 = runs.to.iter().zip(&runs.area).filter(|(to, _)| to.is_none()).map(|(_, a)| a).sum();
        assert!((left - 100.0).abs() < 1e-6, "{left}");
        assert!((0..121).filter(|k| runs.to[*k].is_none()).all(|k| tin.points[k][0] == 0.0));
        assert!(runs.pools(&tin, 0.0).is_empty());
    }

    #[test]
    fn a_valley_gathers_the_water_of_both_banks_in_one_stream() {
        // the banks fall to y = 5, the bed falls to the west
        let tin = ground(|x, y| (y - 5.0).abs() * 0.5 + x * 0.05);
        let streams = Drainage::of(&tin).streams(&tin, 30.0);
        assert_eq!(streams.len(), 1, "{streams:?}");
        let end = streams[0].points.last().unwrap();
        assert_eq!((end[0], end[1]), (0.0, 5.0));
        assert!(streams[0].area > 80.0 && streams[0].points.iter().all(|p| p[1] == 5.0), "{streams:?}");
        assert!(streams[0].points.windows(2).all(|p| p[1][2] <= p[0][2]), "never uphill");
    }

    #[test]
    fn water_stays_in_a_hollow_up_to_its_lowest_rim() {
        // a pit of one point, a metre deep in flat ground that falls nowhere: a pyramid upside down
        let tin = ground(|x, y| if (x, y) == (5.0, 5.0) { -1.0 } else { 0.0 });
        let pools = Drainage::of(&tin).pools(&tin, 0.05);
        assert_eq!(pools.len(), 1);
        assert_eq!((pools[0].at, pools[0].level, pools[0].depth()), ([5.0, 5.0, -1.0], 0.0, 1.0));
        // a third of the ground its six triangles cover, a metre deep
        assert!((pools[0].volume - 1.0).abs() < 1e-6 && pools[0].triangles.len() == 6, "{pools:?}");
        // a hollow less deep than asked is none, and the water runs on over it
        assert!(Drainage::of(&tin).pools(&tin, 1.5).is_empty());
    }

    #[test]
    fn a_hollow_on_a_slope_runs_over_on_its_low_side() {
        let tin = ground(|x, y| x * 0.1 - if (x, y) == (5.0, 5.0) { 1.0 } else { 0.0 });
        let runs = Drainage::of(&tin);
        let pool = &runs.pools(&tin, 0.05)[0];
        assert!((pool.level - 0.4).abs() < 1e-6 && (pool.depth() - 0.9).abs() < 1e-6, "{pool:?}");
        let left: f64 = runs.to.iter().zip(&runs.area).filter(|(to, _)| to.is_none()).map(|(_, a)| a).sum();
        assert!((left - 100.0).abs() < 1e-6, "all of it leaves the surface: {left}");
    }

    #[test]
    fn a_triangle_is_cut_at_the_height_of_the_water() {
        let corners = [[0.0, 0.0, 0.0], [2.0, 0.0, 2.0], [0.0, 2.0, 2.0]];
        assert_eq!(under_water(corners, 1.0), [[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]]);
        assert!((under(corners, 1.0) - 1.0 / 6.0).abs() < 1e-12);
        assert_eq!(under_water(corners, 3.0).len(), 3);
        assert!(under_water(corners, -1.0).is_empty());
    }
}
