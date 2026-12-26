//! Reinforcing bars as an elevation sees them: each as thick as it is, and what a nearer one
//! covers left out.

use super::Segment;
use glam::{DVec2, DVec3};

/// A straight piece of a bar in a view: the ends of its centre line (across, up, and how far
/// away), and its diameter (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenBar {
    pub a: DVec3,
    pub b: DVec3,
    pub diameter: f64,
}

/// Two depths this close are the same (metres): bars that lie in one layer.
const LAYER: f64 = 1e-4;
/// How far a line on the side of a nearer bar still counts as covered by it (metres).
const TOUCH: f64 = 1e-5;
/// The pieces of the ring of a bar seen on its end: so many that it is round at any size, and
/// what a nearer bar covers of it can be left out.
const SEGMENTS: usize = 48;

impl SeenBar {
    /// The stretch of the line `p` → `q` (0 to 1) within the bar's sides, let out by `more`.
    fn covers(&self, p: DVec2, q: DVec2, more: f64) -> Option<(f64, f64)> {
        let (a, b) = (self.a.truncate(), self.b.truncate());
        let long = a.distance(b);
        let way = (b - a) / long;
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        let half = self.diameter / 2.0 + more;
        for (from, to, min, max) in [
            ((p - a).dot(way), (q - a).dot(way), -more, long + more),
            ((p - a).perp_dot(way), (q - a).perp_dot(way), -half, half),
        ] {
            let run = to - from;
            if run.abs() < 1e-12 {
                if from <= min || from >= max {
                    return None;
                }
                continue;
            }
            let (s, t) = ((min - from) / run, (max - from) / run);
            (lo, hi) = (lo.max(s.min(t)), hi.min(s.max(t)));
        }
        (hi - lo > 1e-9).then_some((lo, hi))
    }

    /// How far away its centre line is where it passes `p`.
    fn away(&self, p: DVec2) -> f64 {
        // one seen on its end lies as far as that end: there is no way along it to tell
        let t = if self.on_end() { 0.0 } else { bim_core::predicates::along_segment(p, self.a.truncate(), self.b.truncate()) };
        self.a.z + (self.b.z - self.a.z) * t
    }

    /// Whether it is seen on its end.
    fn on_end(&self) -> bool {
        self.a.truncate().distance(self.b.truncate()) < 1e-6
    }

    /// Its outline: its two sides and its ends, or a ring when it is seen on its end.
    fn outline(&self) -> Vec<(DVec2, DVec2)> {
        let (a, b, r) = (self.a.truncate(), self.b.truncate(), self.diameter / 2.0);
        if self.on_end() {
            let point = |i: usize| a + DVec2::from_angle(std::f64::consts::TAU * i as f64 / SEGMENTS as f64) * r;
            return (0..SEGMENTS).map(|i| (point(i), point(i + 1))).collect();
        }
        let side = (b - a).normalize().perp() * r;
        vec![(a + side, b + side), (a - side, b - side), (a - side, a + side), (b - side, b + side)]
    }
}

/// The lines each of the bars shows: its outline less what a nearer bar covers. Where two of one
/// layer meet, as the sides of a stirrup, the lines within the other are left out too.
pub fn seen_bars(bars: &[SeenBar]) -> Vec<Vec<Segment>> {
    bars.iter().enumerate().map(|(i, bar)| {
        let mut lines = Vec::new();
        for (p, q) in bar.outline() {
            let mut hidden: Vec<(f64, f64)> = Vec::new();
            for (_, other) in bars.iter().enumerate().filter(|(j, o)| *j != i && !o.on_end()) {
                let Some((lo, hi)) = other.covers(p, q, TOUCH) else { continue };
                let middle = p.lerp(q, (lo + hi) / 2.0);
                let nearer = bar.away(middle) - other.away(middle);
                if nearer > LAYER {
                    hidden.push((lo, hi));
                } else if nearer.abs() <= LAYER {
                    hidden.extend(other.covers(p, q, -TOUCH));
                }
            }
            hidden.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut from = 0.0;
            let least = 1e-4 / p.distance(q).max(1e-9);
            let mut push = |s: f64, t: f64| {
                if t - s > least {
                    lines.push([p.lerp(q, s), p.lerp(q, t)].map(|v| v.as_vec2().to_array()));
                }
            };
            for (lo, hi) in hidden {
                push(from, lo);
                from = f64::max(from, hi);
            }
            push(from, 1.0);
        }
        lines
    }).collect()
}

/// The lines each of the bars shows drawn as a line alone, whatever its thickness: its centre
/// line, of those that lie behind each other the first; a ring for one seen on its end, unless
/// it goes on in a line that starts there (the leg of a stirrup seen from its side).
pub fn bar_lines(bars: &[SeenBar]) -> Vec<Vec<Segment>> {
    let mut drawn = std::collections::HashSet::new();
    let goes_on = |at: DVec3| bars.iter().filter(|b| !b.on_end()).any(|b| [b.a, b.b].iter().any(|p| p.distance(at) < 1e-4));
    bars.iter().map(|bar| {
        if bar.on_end() && (goes_on(bar.a) || goes_on(bar.b)) {
            return Vec::new();
        }
        if bar.on_end() {
            return bar.outline().into_iter().map(|(p, q)| [p, q].map(|v| v.as_vec2().to_array())).collect();
        }
        let key = |p: DVec3| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64);
        let (a, b) = (key(bar.a), key(bar.b));
        if drawn.insert((a.min(b), a.max(b))) { vec![[bar.a, bar.b].map(|p| p.truncate().as_vec2().to_array())] } else { Vec::new() }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(a: [f64; 3], b: [f64; 3], diameter: f64) -> SeenBar {
        SeenBar { a: a.into(), b: b.into(), diameter }
    }

    #[test]
    fn a_nearer_bar_covers_the_one_it_crosses() {
        // a stirrup's side before a bar: that is broken where the stirrup passes
        let lying = bar([0.0, 0.0, 0.05], [1.0, 0.0, 0.05], 0.02);
        let leg = bar([0.5, -0.2, 0.036], [0.5, 0.2, 0.036], 0.008);
        let lines = seen_bars(&[lying, leg]).concat();
        let long = |l: &Segment| (l[0][0] - l[1][0]).hypot(l[0][1] - l[1][1]);
        // the bar: two sides in two pieces and two ends; the leg whole
        assert_eq!(lines.len(), 4 + 2 + 4);
        assert_eq!(lines.iter().filter(|l| (long(l) - 0.496).abs() < 1e-4).count(), 4);
        assert_eq!(lines.iter().filter(|l| (long(l) - 0.4).abs() < 1e-4).count(), 2);
        // the other way round the leg is broken
        let far = SeenBar { a: leg.a + DVec3::Z, b: leg.b + DVec3::Z, ..leg };
        assert_eq!(seen_bars(&[lying, far]).concat().iter().filter(|l| (long(l) - 0.19).abs() < 1e-4).count(), 4);
    }

    #[test]
    fn a_bar_straight_behind_an_equal_one_is_not_seen_and_one_on_its_end_is_a_ring() {
        let front = bar([0.0, 0.0, 0.04], [1.0, 0.0, 0.04], 0.012);
        let back = bar([0.0, 0.0, 0.16], [1.0, 0.0, 0.16], 0.012);
        assert_eq!(seen_bars(&[front, back]), [seen_bars(&[front])[0].clone(), Vec::new()]);
        assert_eq!(seen_bars(&[front])[0].len(), 4);
        // as lines: one for both
        assert_eq!(bar_lines(&[front, back]).concat(), [[[0.0, 0.0], [1.0, 0.0]]]);
        // a stirrup seen from its side: no ring where its line goes on away from the eye
        let side = [bar([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.01), bar([0.0, 1.0, 0.0], [0.0, 1.0, 0.3], 0.01)];
        assert_eq!((bar_lines(&side).concat().len(), bar_lines(&side[1..])[0].len()), (1, SEGMENTS));
        // a thicker one behind it shows beside it
        assert!(seen_bars(&[front, SeenBar { diameter: 0.02, ..back }]).concat().len() > 4);
        assert_eq!(seen_bars(&[bar([0.0, 0.0, 0.0], [0.0, 0.0, 0.3], 0.02)])[0].len(), SEGMENTS);
    }

    #[test]
    fn the_sides_of_a_stirrup_run_into_each_other() {
        let corner = [bar([0.0, 0.0, 0.0], [0.0, 0.4, 0.0], 0.01), bar([0.0, 0.0, 0.0], [0.3, 0.0, 0.0], 0.01)];
        // no end across the corner is left whole
        let lines = seen_bars(&corner).concat();
        let within = |v: [f32; 2]| v[0].abs() < 0.0045 && v[1].abs() < 0.0045;
        assert!(!lines.iter().any(|l| within(l[0]) && within(l[1])), "{lines:?}");
    }
}
