//! Placement that reads well, for what the rules of a drawing set put on a plan: a label that
//! would lie over another label, or over the line of an element, is moved aside to the nearest
//! place that is clear, in steps of its own height. What lies where it should stands where the
//! rule puts it.

use glam::DVec2;

/// A box on the plan (model metres): its middle and half its width and height, turned to the
/// axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boxed {
    pub centre: DVec2,
    pub half: DVec2,
}

impl Boxed {
    /// The box of a text of `chars` letters of `size` on paper at `scale`, turned by `angle`,
    /// as its bounds along the axes.
    pub fn of_text(centre: DVec2, chars: usize, size: f64, scale: f64, angle: f64) -> Self {
        let (w, h) = (chars as f64 * size * scale * 0.3 + scale * size * 0.3, scale * size * 0.8);
        let (c, s) = (angle.cos().abs(), angle.sin().abs());
        Self { centre, half: DVec2::new(c * w + s * h, s * w + c * h) }
    }

    fn moved(self, by: DVec2) -> Self {
        Self { centre: self.centre + by, half: self.half }
    }

    /// Whether the two boxes share more than their edges.
    pub fn overlaps(&self, other: &Boxed) -> bool {
        let d = (self.centre - other.centre).abs();
        d.x < self.half.x + other.half.x - 1e-9 && d.y < self.half.y + other.half.y - 1e-9
    }

    /// Whether the line from `a` to `b` passes through the box.
    pub fn crossed_by(&self, a: DVec2, b: DVec2) -> bool {
        let (lo, hi) = (self.centre - self.half, self.centre + self.half);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        let d = b - a;
        for (p, q) in [(-d.x, a.x - lo.x), (d.x, hi.x - a.x), (-d.y, a.y - lo.y), (d.y, hi.y - a.y)] {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    return false;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
                if t0 > t1 {
                    return false;
                }
            }
        }
        true
    }
}

/// How many steps out from its own place a label looks for a clear one.
const REACH: i32 = 6;

/// How far `wanted` is moved to lie clear of the boxes `taken` and the `lines`: nothing when it
/// is clear where it stands, else the nearest clear place found in steps of its own height (going
/// up and to the sides before down). When no place within reach is clear of both, one clear of
/// the boxes will do: a line through a label reads better than two texts over each other.
/// Nothing again when there is none of those either.
pub fn nudge_clear(wanted: Boxed, taken: &[Boxed], lines: &[(DVec2, DVec2)]) -> DVec2 {
    let clear = |at: Boxed| !taken.iter().any(|t| at.overlaps(t)) && !lines.iter().any(|(a, b)| at.crossed_by(*a, *b));
    if clear(wanted) {
        return DVec2::ZERO;
    }
    // only what lies within reach can be in its way
    let reach = Boxed { centre: wanted.centre, half: wanted.half * f64::from(2 * REACH + 1) };
    let lines: Vec<(DVec2, DVec2)> = lines.iter().copied().filter(|(a, b)| reach.crossed_by(*a, *b)).collect();
    let taken: Vec<Boxed> = taken.iter().copied().filter(|t| reach.overlaps(t)).collect();
    let apart = |at: Boxed| !taken.iter().any(|t| at.overlaps(t));
    let step = DVec2::new(wanted.half.y * 2.0, wanted.half.y * 2.0);
    let mut candidates: Vec<(i32, i32)> = (-REACH..=REACH).flat_map(|x| (-REACH..=REACH).map(move |y| (x, y))).filter(|c| *c != (0, 0)).collect();
    // nearest first; at equal distance up before down, then right before left
    candidates.sort_by_key(|&(x, y)| (x * x + y * y, -y, -x));
    // sideways steps are as wide as the label, not as high
    let places: Vec<DVec2> = candidates.into_iter().map(|(x, y)| DVec2::new(f64::from(x) * wanted.half.x * 2.0, f64::from(y) * step.y)).filter(|by| apart(wanted.moved(*by))).collect();
    let free = |by: &&DVec2| { let at = wanted.moved(**by); !lines.iter().any(|(a, b)| at.crossed_by(*a, *b)) };
    if let Some(by) = places.iter().find(free) {
        return *by;
    }
    if apart(wanted) { DVec2::ZERO } else { places.first().copied().unwrap_or(DVec2::ZERO) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Boxed {
        Boxed { centre: DVec2::new(x, y), half: DVec2::new(1.0, 0.2) }
    }

    #[test]
    fn a_label_that_is_clear_stays_where_the_rule_puts_it() {
        assert_eq!(nudge_clear(at(0.0, 0.0), &[at(5.0, 0.0)], &[(DVec2::new(-3.0, 3.0), DVec2::new(3.0, 3.0))]), DVec2::ZERO);
    }

    #[test]
    fn a_label_over_another_moves_up_clear_of_it() {
        let by = nudge_clear(at(0.0, 0.0), &[at(0.0, 0.0)], &[]);
        assert_eq!(by, DVec2::new(0.0, 0.4), "one height up, the nearest clear place");
        assert!(!at(0.0, 0.0).moved(by).overlaps(&at(0.0, 0.0)));
        // boxes that only touch are clear
        assert!(!at(0.0, 0.0).overlaps(&at(2.0, 0.0)));
    }

    #[test]
    fn a_label_with_lines_all_round_it_still_moves_off_another_text() {
        let lines: Vec<(DVec2, DVec2)> = (-60..=60).map(|k| f64::from(k) * 0.1).map(|y| (DVec2::new(-40.0, y), DVec2::new(40.0, y))).collect();
        let by = nudge_clear(at(0.0, 0.0), &[at(0.1, 0.1)], &lines);
        assert!(by != DVec2::ZERO && !at(0.0, 0.0).moved(by).overlaps(&at(0.1, 0.1)), "{by}");
        assert_eq!(nudge_clear(at(0.0, 0.0), &[], &lines), DVec2::ZERO, "nothing gained by moving");
    }

    #[test]
    fn a_label_over_the_line_of_an_element_moves_off_it() {
        let line = (DVec2::new(-5.0, 0.0), DVec2::new(5.0, 0.0));
        let by = nudge_clear(at(0.0, 0.0), &[], &[line]);
        assert!(by != DVec2::ZERO && !at(0.0, 0.0).moved(by).crossed_by(line.0, line.1), "{by}");
        // the line past the end of the box does not count
        assert!(!at(0.0, 0.0).crossed_by(DVec2::new(2.0, -1.0), DVec2::new(2.0, 1.0)));
        assert!(at(0.0, 0.0).crossed_by(DVec2::new(0.5, -1.0), DVec2::new(0.5, 1.0)));
    }

    #[test]
    fn a_label_boxed_in_on_every_side_stays_where_the_rule_puts_it() {
        let wall = Boxed { centre: DVec2::ZERO, half: DVec2::new(100.0, 100.0) };
        assert_eq!(nudge_clear(at(0.0, 0.0), &[wall], &[]), DVec2::ZERO);
    }

    #[test]
    fn a_turned_text_has_the_bounds_of_its_turn() {
        let flat = Boxed::of_text(DVec2::ZERO, 10, 0.0025, 100.0, 0.0);
        let upright = Boxed::of_text(DVec2::ZERO, 10, 0.0025, 100.0, std::f64::consts::FRAC_PI_2);
        assert!((flat.half.x - upright.half.y).abs() < 1e-9 && (flat.half.y - upright.half.x).abs() < 1e-9);
    }
}
