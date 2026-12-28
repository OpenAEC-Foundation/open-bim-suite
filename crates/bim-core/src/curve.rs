//! A smooth curve through points, as the short straight lines a drawing and a sketch have of it.

use glam::DVec2;

/// Points this close are one point (metres).
const MEET: f64 = 1e-4;

/// The point `t` (0 to 1) of the way from `p1` to `p2` of the centripetal Catmull-Rom curve
/// through `p0`, `p1`, `p2` and `p3`: smooth, and without the loops and cusps the uniform one
/// makes where points lie unevenly.
fn catmull_rom(p0: DVec2, p1: DVec2, p2: DVec2, p3: DVec2, t: f64) -> DVec2 {
    let knot = |a: DVec2, b: DVec2| a.distance(b).sqrt().max(1e-9);
    let (t0, t1) = (0.0, knot(p0, p1));
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let u = t1 + (t2 - t1) * t;
    let mix = |a: DVec2, b: DVec2, ta: f64, tb: f64| a * ((tb - u) / (tb - ta)) + b * ((u - ta) / (tb - ta));
    let (a1, a2, a3) = (mix(p0, p1, t0, t1), mix(p1, p2, t1, t2), mix(p2, p3, t2, t3));
    let (b1, b2) = (mix(a1, a2, t0, t2), mix(a2, a3, t1, t3));
    mix(b1, b2, t1, t2)
}

/// How many chords a span of a curve drawn towards control points has, and the whole of one
/// drawn towards three (which has one span of the second degree).
pub const CONTROL_CHORDS: usize = 12;
const THREE_CHORDS: usize = 10;

/// What control point `i` of `n` weighs at `u` along a curve of the third degree that starts in
/// its first control point and ends in its last, its spans one long each (a clamped uniform
/// B-spline).
fn weight(i: usize, n: usize, u: f64) -> f64 {
    let spans = (n - 3) as f64;
    let knot = |k: usize| (k as f64 - 3.0).clamp(0.0, spans);
    fn of(i: usize, degree: usize, u: f64, knot: &dyn Fn(usize) -> f64) -> f64 {
        if degree == 0 {
            return if knot(i) <= u && u < knot(i + 1) { 1.0 } else { 0.0 };
        }
        let part = |from: f64, to: f64, at: f64, rest: f64| if (to - from).abs() > 1e-12 { (at - from) / (to - from) * rest } else { 0.0 };
        part(knot(i), knot(i + degree), u, of(i, degree - 1, u, knot)) + part(knot(i + degree + 1), knot(i + 1), u, of(i + 1, degree - 1, u, knot))
    }
    of(i, 3, u, &knot)
}

/// Where along the curve each of its corners lies and what every control point weighs there:
/// a row per corner. Three control points make one span of the second degree.
fn weights(n: usize) -> Vec<Vec<f64>> {
    if n == 3 {
        return (0..=THREE_CHORDS).map(|k| { let t = k as f64 / THREE_CHORDS as f64; vec![(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t] }).collect();
    }
    let spans = n - 3;
    let mut rows: Vec<Vec<f64>> = (0..spans * CONTROL_CHORDS).map(|k| { let u = k as f64 / CONTROL_CHORDS as f64; (0..n).map(|i| weight(i, n, u)).collect() }).collect();
    // (the end itself is the last control point)
    rows.push((0..n).map(|i| if i + 1 == n { 1.0 } else { 0.0 }).collect());
    rows
}

/// The curve drawn towards control points as the ends of short straight lines: it starts in the
/// first and ends in the last, and is pulled towards the others without going through them. Two
/// points are one line, as of [`through`]; fewer are nothing.
pub fn towards(control: &[DVec2]) -> Vec<DVec2> {
    let mut points: Vec<DVec2> = Vec::with_capacity(control.len());
    for p in control {
        if points.last().is_none_or(|last| last.distance(*p) > MEET) {
            points.push(*p);
        }
    }
    match points.len() {
        0 | 1 => Vec::new(),
        2 => through(&points, false),
        n => weights(n).iter().map(|row| row.iter().zip(&points).fold(DVec2::ZERO, |at, (w, p)| at + *p * *w)).collect(),
    }
}

/// The control points a curve made by [`towards`] was drawn towards, found again from its
/// corners: every corner is a weighted mean of them, so they follow from the corners together.
/// None for corners that no such curve has (those of two points are a curve [`through`] them).
pub fn control_points(curve: &[DVec2]) -> Option<Vec<DVec2>> {
    let chords = curve.len().checked_sub(1)?;
    let n = if chords == THREE_CHORDS { 3 } else if chords >= CONTROL_CHORDS && chords % CONTROL_CHORDS == 0 { chords / CONTROL_CHORDS + 3 } else { return None };
    let rows = weights(n);
    // the least squares of rows · points = corners: (rowsᵀ rows) points = rowsᵀ corners
    let mut left = vec![vec![0.0f64; n]; n];
    let mut right = vec![DVec2::ZERO; n];
    for (row, corner) in rows.iter().zip(curve) {
        for i in 0..n {
            if row[i] == 0.0 {
                continue;
            }
            right[i] += *corner * row[i];
            for j in 0..n {
                left[i][j] += row[i] * row[j];
            }
        }
    }
    for k in 0..n {
        let pivot = (k..n).max_by(|a, b| left[*a][k].abs().total_cmp(&left[*b][k].abs()))?;
        if left[pivot][k].abs() < 1e-12 {
            return None;
        }
        left.swap(k, pivot);
        right.swap(k, pivot);
        for i in k + 1..n {
            let by = left[i][k] / left[k][k];
            if by != 0.0 {
                for j in k..n {
                    left[i][j] -= by * left[k][j];
                }
                right[i] = right[i] - right[k] * by;
            }
        }
    }
    let mut points = vec![DVec2::ZERO; n];
    for k in (0..n).rev() {
        let rest = (k + 1..n).fold(DVec2::ZERO, |sum, j| sum + points[j] * left[k][j]);
        points[k] = (right[k] - rest) / left[k][k];
    }
    let again = towards(&points);
    (again.len() == curve.len() && again.iter().zip(curve).all(|(a, b)| a.distance(*b) < 1e-6)).then_some(points)
}

/// How many chords the span from `a` to `b` of a curve through points gets: about one to half a
/// metre, between [`FEWEST`] and [`MOST`].
fn chords(a: DVec2, b: DVec2) -> usize {
    ((a.distance(b) / 0.5).ceil() as usize).clamp(FEWEST, MOST)
}

const FEWEST: usize = 8;
const MOST: usize = 24;

/// The points a curve made by [`through`] was drawn through, and whether it is closed: found
/// again from its corners, which hold them at the ends of its spans. How many corners on the
/// next point lies follows from the length of the span; of a curve that was scaled since, from
/// the shape of the spans alone. None for corners that no curve through points has.
pub fn fit_points(curve: &[DVec2]) -> Option<(Vec<DVec2>, bool)> {
    let last = curve.len().checked_sub(1).filter(|n| *n > 0)?;
    let closed = curve.len() >= 4 && curve[0].distance(curve[last]) <= MEET;
    let near = |a: DVec2, b: DVec2| a.distance(b) < 1e-6;
    // whether the corners between point `i` of `at` and the next are the curve's there
    let span_fits = |at: &[usize], i: usize, before: DVec2, after: DVec2| {
        let (from, to) = (at[i], at[i + 1]);
        let n = to - from;
        (1..n).all(|k| near(catmull_rom(before, curve[from], curve[to], after, k as f64 / n as f64), curve[from + k]))
    };
    // `at`: the corners that are points so far; every span is looked at as soon as the point
    // after it is known, so a wrong count is let go at once
    fn walk(at: &mut Vec<usize>, last: usize, step: &dyn Fn(usize, usize) -> bool, fits: &dyn Fn(&[usize], bool) -> bool) -> bool {
        let from = at[at.len() - 1];
        if from == last {
            return fits(at, true);
        }
        for next in (from + FEWEST..=(from + MOST).min(last)).rev() {
            if !step(from, next) {
                continue;
            }
            at.push(next);
            if fits(at, false) && walk(at, last, step, fits) {
                return true;
            }
            at.pop();
        }
        false
    }
    let fits = |at: &[usize], done: bool| {
        let (n, p) = (at.len(), |k: usize| curve[at[k]]);
        if !done {
            // the last span but one, between points that all are known
            return n < 4 || span_fits(at, n - 3, p(n - 4), p(n - 1));
        }
        let spans = n - 1;
        if closed && spans < 3 {
            return false;
        }
        let (first, end) = if closed { (p(spans - 1), p(1)) } else { (p(0) * 2.0 - p(1), p(n - 1) * 2.0 - p(n - 2)) };
        span_fits(at, 0, first, if spans > 1 { p(2) } else { end }) && (spans < 2 || span_fits(at, spans - 1, p(spans - 2), end))
    };
    // (a length right on a step may have been rounded either way since it was drawn)
    let as_drawn = |from: usize, to: usize| {
        let (a, b) = (curve[from], curve[to]);
        let (less, more) = (a + (b - a) * (1.0 - 1e-7), a + (b - a) * (1.0 + 1e-7));
        chords(a, less) == to - from || chords(a, more) == to - from
    };
    let any = |_: usize, _: usize| true;
    let steps: [&dyn Fn(usize, usize) -> bool; 2] = [&as_drawn, &any];
    let at = steps.into_iter().find_map(|step| {
        let mut at = vec![0];
        walk(&mut at, last, step, &fits).then_some(at)
    })?;
    let points = at[..at.len() - usize::from(closed)].iter().map(|&k| curve[k]).collect();
    Some((points, closed))
}

/// Which span of the curve [`through`] these points its chord `k` is of.
pub fn span_of(points: &[DVec2], closed: bool, k: usize) -> usize {
    let n = points.len();
    let spans = if closed { n } else { n.saturating_sub(1) };
    let mut passed = 0;
    (0..spans).find(|&s| { passed += chords(points[s], points[(s + 1) % n]); k < passed }).unwrap_or(spans.saturating_sub(1))
}

/// The curve through `points` as the ends of short straight lines, each point one of them: smooth
/// through them, and running on to the first point again where `closed` (of three points at
/// least). Two points are one line; fewer are nothing.
pub fn through(points: &[DVec2], closed: bool) -> Vec<DVec2> {
    let mut through: Vec<DVec2> = Vec::with_capacity(points.len());
    for p in points {
        if through.last().is_none_or(|last| last.distance(*p) > MEET) {
            through.push(*p);
        }
    }
    let n = through.len();
    if n < 2 {
        return Vec::new();
    }
    let closed = closed && n >= 3;
    let spans = if closed { n } else { n - 1 };
    let at = |k: isize| -> DVec2 {
        match (closed, k) {
            (true, k) => through[k.rem_euclid(n as isize) as usize],
            // an open curve runs on past its ends as straight as it came
            (false, k) if k < 0 => through[0] * 2.0 - through[1],
            (false, k) if k >= n as isize => through[n - 1] * 2.0 - through[n - 2],
            (false, k) => through[k as usize],
        }
    };
    let mut curve = vec![through[0]];
    for span in 0..spans as isize {
        let (p0, p1, p2, p3) = (at(span - 1), at(span), at(span + 1), at(span + 2));
        let n = chords(p1, p2);
        for k in 1..n {
            curve.push(catmull_rom(p0, p1, p2, p3, k as f64 / n as f64));
        }
        curve.push(p2);
    }
    // a closed curve ends exactly where it began, so the lines make a loop
    if closed {
        if let Some(last) = curve.last_mut() {
            *last = through[0];
        }
    }
    curve
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_points_a_curve_was_drawn_through_are_found_again() {
        let p = DVec2::new;
        // spans of every length: short ones of 8 chords, a long one of 24, one in between
        let open = vec![p(0.0, 0.0), p(1.0, 2.0), p(3.5, 2.5), p(4.0, -1.0), p(20.0, 3.0), p(20.3, 3.1)];
        let (found, closed) = fit_points(&through(&open, false)).expect("an open curve");
        assert!(!closed && found.len() == open.len() && found.iter().zip(&open).all(|(a, b)| a.distance(*b) < 1e-9), "{found:?}");
        let ring = vec![p(0.0, 0.0), p(4.0, 0.0), p(5.0, 3.0), p(2.0, 5.0), p(-1.0, 2.5)];
        let (found, closed) = fit_points(&through(&ring, true)).expect("a closed curve");
        assert!(closed && found.len() == ring.len() && found.iter().zip(&ring).all(|(a, b)| a.distance(*b) < 1e-9), "{found:?}");
        // turned, mirrored and scaled it is the same curve, though its lengths ask other chords
        for by in [0.1, 0.37, 2.0, 15.0] {
            for (points, closed) in [(&open, false), (&ring, true)] {
                let map = |q: &DVec2| DVec2::new(-q.y, q.x) * by + p(3.0, -2.0);
                let scaled: Vec<DVec2> = through(points, closed).iter().map(map).collect();
                let (found, shut) = fit_points(&scaled).expect("a scaled curve");
                assert!(shut == closed && found.len() == points.len() && found.iter().zip(points).all(|(a, b)| a.distance(map(b)) < 1e-6), "{by}: {found:?}");
            }
        }
        // a curve drawn towards control points is no curve through points, and the other way
        assert!(fit_points(&towards(&open)).is_none() && control_points(&through(&open, false)).is_none());
        // two points are a straight line of chords; corners of no curve have no points
        assert_eq!(fit_points(&through(&[p(0.0, 0.0), p(3.0, 0.0)], false)).map(|f| f.0.len()), Some(2));
        assert!(fit_points(&[p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)]).is_none());
    }

    #[test]
    fn the_control_points_a_curve_was_drawn_towards_are_found_again() {
        let p = DVec2::new;
        for control in [
            vec![p(0.0, 0.0), p(2.0, 3.0), p(5.0, 0.0)],
            vec![p(0.0, 0.0), p(1.0, 2.0), p(3.5, 2.5), p(4.0, -1.0)],
            vec![p(0.0, 0.0), p(1.0, 2.0), p(3.5, 2.5), p(4.0, -1.0), p(20.0, 3.0), p(20.3, 3.1), p(18.0, 9.0), p(12.0, 7.5)],
        ] {
            let curve = towards(&control);
            // it starts in the first and ends in the last, and goes through none between
            assert!(curve[0].distance(control[0]) < 1e-12 && curve[curve.len() - 1].distance(control[control.len() - 1]) < 1e-12);
            assert!(control[1..control.len() - 1].iter().all(|c| curve.iter().all(|q| q.distance(*c) > 0.05)), "{control:?}");
            let found = control_points(&curve).expect("its control points");
            assert!(found.len() == control.len() && found.iter().zip(&control).all(|(a, b)| a.distance(*b) < 1e-7), "{found:?}");
        }
        assert!(control_points(&[p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)]).is_none());
    }
}
