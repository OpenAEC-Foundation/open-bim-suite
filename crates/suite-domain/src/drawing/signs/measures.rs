//! The signs that measure what they are drawn on, and the cloud round what was changed. Each keeps
//! the points it was clicked at (`points`) and says its figure from those, unless it has a `text`.

use super::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const HEAD: f64 = 1.88;
const HEAD_HALF: f64 = 0.39;
/// How far a figure stands off its line (millimetres of paper).
const OFF: f64 = 0.8;

/// A length in millimetres, or an angle in degrees: without decimals it does not need.
fn short(v: f64, decimals: usize) -> String {
    let said = format!("{v:.decimals$}");
    if said.contains('.') { said.trim_end_matches('0').trim_end_matches('.').to_string() } else { said }
}

struct Look<'a> {
    ink: [u8; 3],
    size: f64,
    said: Option<&'a str>,
}

impl<'a> Look<'a> {
    fn of(s: &'a Value) -> Self {
        Look { ink: colour(&s["color"]).unwrap_or(BLACK), size: number(&s["size"], LARGE), said: s["text"].as_str().filter(|t| !t.trim().is_empty()) }
    }
}

impl Draw {
    /// `text` in the middle over the line through `at` that runs along `along`, to be read from
    /// below or from the right.
    fn over(&mut self, at: DVec2, along: DVec2, text: &str, look: &Look) {
        let mut angle = along.to_angle();
        if angle > FRAC_PI_2 + 1e-6 {
            angle -= PI;
        } else if angle <= -FRAC_PI_2 + 1e-6 {
            angle += PI;
        }
        let set = Set { align: Align::Center, angle, colour: look.ink, ..Set::of(look.size) };
        let foot = at + DVec2::from_angle(angle + FRAC_PI_2) * OFF * self.mm;
        let outline = self.text_box(foot, text, set);
        self.mask(&outline);
        self.text(foot, text, set);
    }

    /// An arc about `c` with a head at both its ends.
    fn measured_arc(&mut self, c: DVec2, r: f64, from: f64, sweep: f64, ink: [u8; 3]) {
        let n = ((sweep.abs() / TAU * 72.0).ceil() as usize).max(4);
        let round = Self::arc(c, r, from, sweep, n);
        self.path(&round, 0.13, ink);
        // (the heads lie on the arc: they come from as far along it as they are long)
        let back = (HEAD * self.mm / r.max(1e-9)).min(sweep.abs()) * sweep.signum();
        let at = |t: f64| c + DVec2::from_angle(t) * r;
        self.head(at(from + back), at(from), HEAD, HEAD_HALF, ink);
        self.head(at(from + sweep - back), at(from + sweep), HEAD, HEAD_HALF, ink);
    }

    /// The line from what is measured, `a`, to just past the arc about `c` at `r`.
    fn witness(&mut self, c: DVec2, a: DVec2, r: f64, ink: [u8; 3]) {
        let (far, out) = (c.distance(a), (a - c).normalize_or_zero());
        let past = if r >= far { r + self.mm } else { r - self.mm };
        self.line(a, c + out * past, 0.13, ink);
    }
}

/// The angle at the second point between the first and the third, its arc where the fourth is: on
/// the other side of the two lines it is what is left of the full turn.
pub(super) fn angle(d: &mut Draw, s: &Value) {
    let look = Look::of(s);
    let all = points(&s["points"]);
    let [a, v, b, ref rest @ ..] = all[..] else { return d.path(&all, 0.13, look.ink) };
    let (from, to) = ((a - v).to_angle(), (b - v).to_angle());
    let near = (to - from + PI).rem_euclid(TAU) - PI;
    let place = rest.first().copied().unwrap_or_else(|| v + DVec2::from_angle(from + near / 2.0) * a.distance(v).min(b.distance(v)) * 0.6);
    // how far round from the first line the arc's place lies, the way the angle goes
    let round = ((place - v).to_angle() - from) * near.signum();
    let sweep = if round.rem_euclid(TAU) <= near.abs() { near } else { near - TAU * near.signum() };
    let r = place.distance(v);
    if r < 1e-9 || !sweep.is_finite() || sweep == 0.0 {
        return;
    }
    d.witness(v, a, r, look.ink);
    d.witness(v, b, r, look.ink);
    d.measured_arc(v, r, from, sweep, look.ink);
    let middle = DVec2::from_angle(from + sweep / 2.0);
    let says = look.said.map_or_else(|| format!("{}°", short(sweep.abs().to_degrees(), 1)), str::to_string);
    d.over(v + middle * r, middle.perp(), &says, &look);
}

/// The radius from the first point, the centre, to the second on the circle; with `diameter` the
/// whole of it.
pub(super) fn radius(d: &mut Draw, s: &Value) {
    let look = Look::of(s);
    let [c, p, ..] = points(&s["points"])[..] else { return };
    let (r, mm) = (c.distance(p), d.mm);
    if r < 1e-9 {
        return;
    }
    let whole = s["diameter"] == true;
    let from = if whole { c * 2.0 - p } else { c };
    d.line(from, p, 0.13, look.ink);
    d.head(from, p, HEAD, HEAD_HALF, look.ink);
    if whole {
        d.head(p, from, HEAD, HEAD_HALF, look.ink);
    }
    for arm in [DVec2::X, DVec2::Y] {
        d.line(c - arm * 1.2 * mm, c + arm * 1.2 * mm, 0.13, look.ink);
    }
    let says = look.said.map_or_else(|| if whole { format!("⌀{}", short(r * 2000.0, 0)) } else { format!("R {}", short(r * 1000.0, 0)) }, str::to_string);
    // (that of a diameter stands beside the cross in the middle)
    d.over(if whole { c.lerp(p, 0.5) } else { from.midpoint(p) }, p - c, &says, &look);
}

/// The circle through three points: its centre. None when they are in line.
fn centre(a: DVec2, b: DVec2, c: DVec2) -> Option<DVec2> {
    let (u, v) = (b - a, c - a);
    let d = 2.0 * u.perp_dot(v);
    let span = u.length().max(v.length());
    (d.abs() > 1e-9 * span * span).then(|| a + DVec2::new(v.y * u.length_squared() - u.y * v.length_squared(), u.x * v.length_squared() - v.x * u.length_squared()) / d)
}

/// How long the arc from the first point through the second to the third is, said on an arc beside
/// it where the fourth is.
pub(super) fn arc_length(d: &mut Draw, s: &Value) {
    let look = Look::of(s);
    let all = points(&s["points"]);
    let [a, through, b, ref rest @ ..] = all[..] else { return d.path(&all, 0.13, look.ink) };
    let Some(c) = centre(a, through, b) else { return d.path(&all[..3], 0.13, look.ink) };
    let angle = |q: DVec2| (q - c).to_angle();
    let turn = |x: f64| x.rem_euclid(TAU);
    let whole = turn(angle(b) - angle(a));
    let sweep = if turn(angle(through) - angle(a)) <= whole { whole } else { whole - TAU };
    let r = rest.first().map_or(c.distance(a), |q| q.distance(c));
    if r < 1e-9 {
        return;
    }
    d.witness(c, a, r, look.ink);
    d.witness(c, b, r, look.ink);
    d.measured_arc(c, r, angle(a), sweep, look.ink);
    let middle = DVec2::from_angle(angle(a) + sweep / 2.0);
    let says = look.said.map_or_else(|| short(c.distance(a) * sweep.abs() * 1000.0, 0), str::to_string);
    let set = Set { align: Align::Center, ..Set::of(look.size) };
    let from = d.ops.len();
    d.over(c + middle * r, middle.perp(), &says, &look);
    // an arc over the figure tells it from the length of a line
    if let Some(Op::Text(t)) = d.ops[from..].iter().find(|op| matches!(op, Op::Text(_))) {
        let (foot, along) = (DVec2::from(t.at), DVec2::from_angle(t.angle));
        let wide = d.width(&says, set);
        let bow: Vec<DVec2> = (0..=8).map(|k| k as f64 / 8.0).map(|t| foot + along * wide * t + along.perp() * (look.size * 0.85 + 2.8 * t * (1.0 - t)) * d.mm).collect();
        d.path(&bow, 0.13, look.ink);
    }
}

/// Where the first point is, said at the second: along and across on a plan, its height on an
/// upright view.
pub(super) fn coordinate(d: &mut Draw, s: &Value) {
    let look = Look::of(s);
    let all = points(&s["points"]);
    let [p, ref rest @ ..] = all[..] else { return };
    let mm = d.mm;
    for arm in [DVec2::ONE, DVec2::new(1.0, -1.0)] {
        d.line(p - arm * 0.9 * mm, p + arm * 0.9 * mm, 0.18, look.ink);
    }
    let Some(&q) = rest.first() else { return };
    let says = if s["upright"] == true { vec![format!("H {}", short(p.y * 1000.0, 0))] } else { vec![format!("X {}", short(p.x * 1000.0, 0)), format!("Y {}", short(p.y * 1000.0, 0))] };
    let set = Set { colour: look.ink, ..Set::of(look.size) };
    let wide = says.iter().map(|t| d.width(t, set)).fold(0.0, f64::max) + 2.0 * OFF * mm;
    let left = q.x < p.x;
    let start = if left { q - DVec2::X * wide } else { q };
    d.line(p, q, 0.13, look.ink);
    d.line(start, start + DVec2::X * wide, 0.13, look.ink);
    // the first over the line it stands on, the second under it
    for (k, text) in says.iter().enumerate() {
        let up = if k == 0 { OFF } else { -OFF - 0.75 * look.size };
        let foot = start + DVec2::new(OFF, up) * mm;
        let outline = d.text_box(foot, text, set);
        d.mask(&outline);
        d.text(foot, text, set);
    }
}

/// An arrow down a slope, with how steep it is: on an upright view by itself, on a plan as typed.
pub(super) fn slope(d: &mut Draw, s: &Value) {
    let look = Look::of(s);
    let [mut a, mut b, ..] = points(&s["points"])[..] else { return };
    let upright = s["upright"] == true;
    if upright && b.y > a.y {
        std::mem::swap(&mut a, &mut b);
    }
    d.line(a, b, 0.18, look.ink);
    d.head(a, b, HEAD, HEAD_HALF, look.ink);
    let steep = || {
        let (run, fall) = ((b.x - a.x).abs(), a.y - b.y);
        // as a slope of so much in one while it is slight, else in degrees
        if fall < 1e-6 { "0°".to_string() } else if fall <= run * 0.25 { format!("1:{}", short(run / fall, 1)) } else { format!("{}°", short(fall.atan2(run).to_degrees(), 1)) }
    };
    if let Some(says) = look.said.map(str::to_string).or_else(|| upright.then(steep)) {
        d.over(a.midpoint(b), b - a, &says, &look);
    }
}

/// A cloud round what was changed, its bumps outward and as large on paper at every scale; with a
/// `text` the change it is of stands in a triangle at its first corner.
pub(super) fn cloud(d: &mut Draw, s: &Value) {
    let round = points(&s["points"]);
    let (width, ink) = (number(&s["width"], 0.18), colour(&s["color"]).unwrap_or(BLACK));
    if round.len() < 3 {
        return d.path(&round, width, ink);
    }
    let pairs = || round.iter().copied().zip(round.iter().copied().cycle().skip(1));
    let area: f64 = pairs().map(|(a, b)| a.perp_dot(b)).sum();
    let bump = number(&s["length"], 5.0).max(0.5) * d.mm;
    for (a, b) in pairs() {
        let n = ((a.distance(b) / bump).round() as usize).clamp(1, 2000);
        let out = (a - b).normalize_or_zero().perp() * area.signum();
        for k in 0..n {
            let (p, q) = (a.lerp(b, k as f64 / n as f64), a.lerp(b, (k + 1) as f64 / n as f64));
            let (middle, half) = (p.midpoint(q), (q - p) / 2.0);
            let bow: Vec<DVec2> = (0..=8).map(|k| PI * k as f64 / 8.0).map(|t| middle - half * t.cos() + out * half.length() * 0.7 * t.sin()).collect();
            d.path(&bow, width, ink);
        }
    }
    let Some(of) = s["text"].as_str().map(str::trim).filter(|t| !t.is_empty()) else { return };
    let corners = [90.0f64, 210.0, 330.0].map(|t| round[0] + DVec2::from_angle(t.to_radians()) * 4.2 * d.mm);
    d.mask(&corners);
    d.path(&[corners[0], corners[1], corners[2], corners[0]], width, ink);
    d.text(round[0] - DVec2::Y * 1.1 * d.mm, of, Set { align: Align::Center, bold: true, colour: ink, ..Set::of(SMALL) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn drawn(sign: Value) -> Vec<Op> {
        edit::one(&Document::default(), &sign, 50.0)
    }

    fn says(sign: Value) -> Vec<String> {
        drawn(sign).into_iter().filter_map(|op| if let Op::Text(t) = op { Some(t.text) } else { None }).collect()
    }

    #[test]
    fn an_angle_is_said_on_the_side_its_arc_is_on() {
        let at = |place: [f64; 2]| says(json!({"kind": "angle", "points": [[2.0, 0.0], [0.0, 0.0], [0.0, 3.0], place]}));
        assert_eq!(at([1.0, 1.0]), ["90°"]);
        assert_eq!(at([-1.0, -1.0]), ["270°"]);
        // the other way round it is as large
        assert_eq!(says(json!({"kind": "angle", "points": [[0.0, 3.0], [0.0, 0.0], [2.0, 0.0], [1.0, 1.0]]})), ["90°"]);
        assert_eq!(says(json!({"kind": "angle", "points": [[1.0, 0.0], [0.0, 0.0], [2.0, 1.0], [1.0, 0.2]]})), ["26.6°"]);
        // what is typed goes before it, and two points are only the line so far
        assert_eq!(says(json!({"kind": "angle", "text": "haaks", "points": [[2.0, 0.0], [0.0, 0.0], [0.0, 3.0]]})), ["haaks"]);
        assert!(says(json!({"kind": "angle", "points": [[2.0, 0.0], [0.0, 0.0]]})).is_empty());
    }

    #[test]
    fn a_circle_is_measured_by_its_radius_its_diameter_and_along_it() {
        assert_eq!(says(json!({"kind": "radius", "points": [[0.0, 0.0], [1.2, 0.0]]})), ["R 1200"]);
        // (the sign for a diameter is drawn, a ring and three lines before the figure)
        let whole = |text: Value| drawn(json!({"kind": "radius", "diameter": true, "text": text, "points": [[0.0, 0.0], [1.2, 0.0]]}));
        assert_eq!(says(json!({"kind": "radius", "diameter": true, "points": [[0.0, 0.0], [1.2, 0.0]]})), ["2400"]);
        assert!(whole(Value::Null).len() > whole(json!("2400")).len());
        let half = PI * 1000.0;
        for through in [[0.0, 1.0], [0.0, -1.0]] {
            assert_eq!(says(json!({"kind": "arc-length", "points": [[1.0, 0.0], through, [-1.0, 0.0], [0.0, 1.5]]})), [format!("{half:.0}")]);
        }
        // points in line are no arc
        assert!(says(json!({"kind": "arc-length", "points": [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]})).is_empty());
    }

    #[test]
    fn a_point_and_a_slope_say_what_their_view_shows_of_them() {
        assert_eq!(says(json!({"kind": "coordinate", "points": [[1.5, -2.0], [3.0, 1.0]]})), ["X 1500", "Y -2000"]);
        assert_eq!(says(json!({"kind": "coordinate", "upright": true, "points": [[1.5, 2.8], [3.0, 1.0]]})), ["H 2800"]);
        assert_eq!(says(json!({"kind": "slope", "upright": true, "points": [[0.0, 0.0], [5.0, 0.1]]})), ["1:50"]);
        assert_eq!(says(json!({"kind": "slope", "upright": true, "points": [[0.0, 1.0], [1.0, 0.0]]})), ["45°"]);
        // a plan does not show how steep it is: only what is typed
        assert!(says(json!({"kind": "slope", "points": [[0.0, 0.0], [5.0, 0.1]]})).is_empty());
        assert_eq!(says(json!({"kind": "slope", "text": "1:100", "points": [[0.0, 0.0], [5.0, 0.1]]})), ["1:100"]);
    }

    #[test]
    fn a_cloud_bulges_outward_whichever_way_it_was_drawn_and_names_its_change() {
        let mut round = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]];
        for _ in 0..2 {
            let ops = drawn(json!({"kind": "cloud", "text": "B", "points": round}));
            let reach = ops.iter().filter_map(|op| if let Op::Line(a, ..) = op { Some(a[1]) } else { None }).fold((0.0f64, 0.0f64), |(lo, hi), y| (lo.min(y), hi.max(y)));
            assert!(reach.0 < -0.05 && reach.1 > 1.05, "{reach:?}");
            assert_eq!(ops.iter().filter(|op| matches!(op, Op::Text(t) if t.text == "B")).count(), 1);
            round.reverse();
        }
        // as many bumps as fit at the scale: at 1 to 50 one is a quarter of a metre
        let lines = drawn(json!({"kind": "cloud", "points": round})).len();
        assert_eq!(lines, (8 + 4 + 8 + 4) * 8);
    }
}
