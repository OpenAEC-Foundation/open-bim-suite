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
        // a longer span gets more chords: about one to half a metre, between 8 and 24
        let chords = ((p1.distance(p2) / 0.5).ceil() as usize).clamp(8, 24);
        for k in 1..chords {
            curve.push(catmull_rom(p0, p1, p2, p3, k as f64 / chords as f64));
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
