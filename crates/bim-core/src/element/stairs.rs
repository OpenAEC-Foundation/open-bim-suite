//! Stairs: the shape of a stair in plan, its sizes, its treads and steps, and its solids and
//! railing.

use super::*;
use i_overlay::core::{fill_rule::FillRule, overlay_rule::OverlayRule};
use i_overlay::float::single::SingleFloatOverlay;

/// Where the treads of a stair lie in plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StairShape {
    /// Along a line from its foot, `width` wide: a flight on every stretch of `path`, and a
    /// landing (a tread as wide as the stair is) on every corner of it, or that landing cut into
    /// `winders` treads that turn round its inner corner.
    Run {
        path: Vec<DVec2>,
        width: f64,
        #[serde(default, skip_serializing_if = "none")]
        winders: usize,
    },
    /// Round `centre`: `foot` is where the front of its lowest tread meets its outer edge, and it
    /// turns `turn` radians on its way up (above zero: anticlockwise). Its treads are `width`
    /// long, measured from the outer edge.
    Spiral { centre: DVec2, foot: DVec2, width: f64, turn: f64 },
    /// Within an outline: the outline is cut into treads across the way it climbs, from `foot`
    /// to `head`. What of the outline lies before the foot or past the head is left out. Where the
    /// outline turns inwards a tread may be in parts, all as high.
    Outline { outline: Vec<DVec2>, foot: DVec2, head: DVec2 },
}

impl StairShape {
    /// Its points in plan, to move or turn it by.
    pub fn points_mut(&mut self) -> Box<dyn Iterator<Item = &mut DVec2> + '_> {
        match self {
            StairShape::Run { path, .. } => Box::new(path.iter_mut()),
            StairShape::Outline { outline, foot, head } => Box::new(outline.iter_mut().chain([foot, head])),
            StairShape::Spiral { centre, foot, .. } => Box::new([centre, foot].into_iter()),
        }
    }
}

/// How high a stair's handrail is above the treads, and how thick its balusters and its handrail
/// are (metres).
pub const RAILING_HEIGHT: f64 = 0.9;
pub const RAILING_SIZE: f64 = 0.04;

/// The widest eye of a spiral stair that a newel fills, across (metres).
pub(super) const NEWEL: f64 = 0.4;

/// The railing of a stair along a line: on both sides of every flight a baluster on the middle of
/// every tread, and a handrail from each to the next; of a spiral one the same along its outer
/// edge. A landing, winders and a stair in an outline have none.
pub fn stair_railing(base: f64, height: f64, risers: usize, shape: &StairShape) -> Result<Vec<Solid>, Refusal> {
    let rise = height / risers.max(1) as f64;
    let inset = RAILING_SIZE;
    let bar = Profile::rectangle(RAILING_SIZE, RAILING_SIZE)?;
    let mut solids = Vec::new();
    if let StairShape::Spiral { centre, foot, turn, .. } = shape {
        let (treads, out) = (stair_treads(risers, shape)?.len(), *foot - *centre);
        let out = out * (1.0 - inset / out.length());
        let mut before: Option<DVec3> = None;
        for k in 0..treads {
            let at = *centre + DVec2::from_angle(turn * (k as f64 + 0.5) / treads as f64).rotate(out);
            let low = at.extend(base + (k + 1) as f64 * rise);
            let top = low + DVec3::Z * RAILING_HEIGHT;
            solids.push(Solid::extrude(&bar, &Axes::new(low, DVec3::X, DVec3::Z)?, RAILING_HEIGHT)?);
            if let Some(a) = before.replace(top) {
                solids.push(Solid::extrude(&bar, &Axes::new(a, DVec3::Z, top - a)?, a.distance(top))?);
            }
        }
        return Ok(solids);
    }
    let StairShape::Run { .. } = shape else { return Ok(Vec::new()) };
    // the tops of the balusters of the tread before, on its right and its left side
    let mut before: Option<([DVec3; 2], DVec2)> = None;
    for (ring, step, landing) in stair_steps(risers, shape)? {
        // a flight's tread is a rectangle from its near edge to its far one: its right side from
        // corner 0 to 1, its left from 3 to 2 (see `stair_steps`); a landing has none
        if landing || ring.len() != 4 {
            before = None;
            continue;
        }
        let way = (ring[1] - ring[0]).normalize_or_zero();
        let across = (ring[3] - ring[0]).normalize_or_zero();
        let top = base + step as f64 * rise;
        let feet = [(ring[0] + ring[1]) / 2.0 + across * inset, (ring[3] + ring[2]) / 2.0 - across * inset];
        let tops = feet.map(|f| f.extend(top + RAILING_HEIGHT));
        for foot in feet {
            solids.push(Solid::extrude(&bar, &Axes::new(foot.extend(top), DVec3::X, DVec3::Z)?, RAILING_HEIGHT)?);
        }
        // the handrail from the tread before, when it is of the same flight
        if let Some((from, _)) = before.filter(|(_, w)| w.distance(way) <= 1e-9) {
            for (a, b) in from.into_iter().zip(tops) {
                solids.push(Solid::extrude(&bar, &Axes::new(a, DVec3::Z, b - a)?, a.distance(b))?);
            }
        }
        before = Some((tops, way));
    }
    Ok(solids)
}

/// The sizes a stair is judged by (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StairSizes {
    /// How high every step is.
    pub riser: f64,
    /// The shallowest tread, on the line in the middle of the stair.
    pub tread: f64,
    /// None for a stair in an outline, which has no one width.
    pub width: Option<f64>,
    /// The size of its landings, both ways, where it has any.
    pub landing: Option<f64>,
}

/// The sizes of a stair `height` high of `risers` steps.
pub fn stair_sizes(height: f64, risers: usize, shape: &StairShape) -> Result<StairSizes, Refusal> {
    let steps = stair_steps(risers, shape)?;
    let riser = height / risers as f64;
    let sizes = |tread, width, landing| StairSizes { riser, tread, width, landing };
    Ok(match shape {
        StairShape::Run { path, width, winders } => {
            // a tread's front runs from corner 0 to 1 (see `stair_steps`)
            let straight = steps.iter().filter(|(_, _, landing)| !landing).map(|(ring, ..)| ring[0].distance(ring[1])).fold(f64::INFINITY, f64::min);
            let turns = || path.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1]).abs());
            if *winders > 1 {
                // round the inner corner, half the width out
                let turned = turns().map(|turn| turn / *winders as f64 * width / 2.0).fold(f64::INFINITY, f64::min);
                sizes(straight.min(turned), Some(*width), None)
            } else {
                sizes(straight, Some(*width), (path.len() > 2).then_some(*width))
            }
        }
        StairShape::Spiral { centre, foot, width, turn } => sizes(turn.abs() * (centre.distance(*foot) - width / 2.0) / (risers - 1) as f64, Some(*width), None),
        StairShape::Outline { foot, head, .. } => sizes(foot.distance(*head) / (risers - 1) as f64, None, None),
    })
}

/// The fewest steps a stair has.
pub const FEWEST_RISERS: usize = 2;

/// The treads of a stair in plan, from its foot up, each a polygon (anticlockwise) with how many
/// steps above the base its top is. A landing is a tread among them.
pub fn stair_treads(risers: usize, shape: &StairShape) -> Result<Vec<(Vec<DVec2>, usize)>, Refusal> {
    Ok(stair_steps(risers, shape)?.into_iter().map(|(ring, step, _)| (ring, step)).collect())
}

/// The treads of [`stair_treads`], each with whether it is a landing.
pub(super) fn stair_steps(risers: usize, shape: &StairShape) -> Result<Vec<(Vec<DVec2>, usize, bool)>, Refusal> {
    if risers < FEWEST_RISERS || risers > 10_000 {
        return Err(Refusal::NotPositive);
    }
    let treads = risers - 1;
    let ccw = |mut ring: Vec<DVec2>| {
        let area: f64 = (0..ring.len()).map(|i| ring[i].perp_dot(ring[(i + 1) % ring.len()])).sum();
        if area < 0.0 {
            ring.reverse();
        }
        ring
    };
    match shape {
        StairShape::Run { path, width, winders } => {
            if path.len() < 2 || !positive(*width) || path.iter().any(|p| !p.is_finite()) {
                return Err(Refusal::NotPositive);
            }
            let half = width / 2.0;
            let flights = path.len() - 1;
            // each flight between its landings: where it starts, the way it runs and how long it is
            let mut runs = Vec::with_capacity(flights);
            for i in 0..flights {
                let dir = (path[i + 1] - path[i]).try_normalize().ok_or(Refusal::ZeroLength)?;
                let from = path[i] + if i > 0 { dir * half } else { DVec2::ZERO };
                let to = path[i + 1] - if i + 1 < flights { dir * half } else { DVec2::ZERO };
                let length = (to - from).dot(dir);
                if length <= LINEAR_TOLERANCE {
                    return Err(Refusal::NotPositive);
                }
                runs.push((from, dir, length));
            }
            // the treads that are no landing, shared out by the flights' lengths, one each at least
            let landings = (flights - 1).saturating_mul((*winders).max(1));
            if treads < landings + flights {
                return Err(Refusal::NotPositive);
            }
            let free = treads - landings;
            let total: f64 = runs.iter().map(|r| r.2).sum();
            let mut counts: Vec<usize> = runs.iter().map(|r| ((free as f64 * r.2 / total).floor() as usize).max(1)).collect();
            // what rounding left over goes to the flights with the deepest treads; too many come
            // off those with the shallowest
            while counts.iter().sum::<usize>() < free {
                let k = (0..flights).max_by(|a, b| (runs[*a].2 / counts[*a] as f64).total_cmp(&(runs[*b].2 / counts[*b] as f64))).unwrap_or(0);
                counts[k] += 1;
            }
            while counts.iter().sum::<usize>() > free {
                let Some(k) = (0..flights).filter(|k| counts[*k] > 1).min_by(|a, b| (runs[*a].2 / counts[*a] as f64).total_cmp(&(runs[*b].2 / counts[*b] as f64))) else { return Err(Refusal::NotPositive) };
                counts[k] -= 1;
            }
            let mut out = Vec::with_capacity(treads);
            let mut step = 0;
            for (i, ((from, dir, length), count)) in runs.iter().zip(&counts).enumerate() {
                let (going, left) = (length / *count as f64, dir.perp() * half);
                for j in 0..*count {
                    let (a, b) = (*from + *dir * (j as f64 * going), *from + *dir * ((j + 1) as f64 * going));
                    step += 1;
                    out.push((vec![a - left, b - left, b + left, a + left], step, false));
                }
                if i + 1 < flights {
                    // the landing: between the end of this flight and the start of the next, out
                    // to its outer corner
                    let (next, way, _) = runs[i + 1];
                    let (end, corner) = (*from + *dir * *length, path[i + 1]);
                    let across = way.perp() * half;
                    let points = [end - left, end + left, next - across, next + across, corner + (*dir - way) * half, corner - (*dir - way) * half];
                    let whole = hull(&points);
                    // winders: the landing cut by lines from its inner corner, each as far round
                    // from the last as the next
                    let bend = dir.perp_dot(way).atan2(dir.dot(way));
                    let inner = if bend > 0.0 { (end + left + next + across) / 2.0 } else { (end - left + next - across) / 2.0 };
                    // (out over the end of this flight, away from the inner corner)
                    let out_there = if bend > 0.0 { -dir.perp() } else { dir.perp() };
                    let n = (*winders).max(1);
                    for k in 0..n {
                        let mut ring = whole.clone();
                        for (line, past) in [(k, true), (k + 1, false)] {
                            if line > 0 && line < n {
                                let ray = DVec2::from_angle(bend * line as f64 / n as f64).rotate(out_there);
                                // (what lies further round is on the side the stair climbs to)
                                ring = clip(&ring, inner, ray.perp() * bend.signum(), 0.0, past);
                            }
                        }
                        if ring.len() < 3 {
                            return Err(Refusal::NotPositive);
                        }
                        step += 1;
                        out.push((ring, step, true));
                    }
                }
            }
            Ok(out)
        }
        StairShape::Spiral { centre, foot, width, turn } => {
            let out = *foot - *centre;
            let (outer, inner) = (out.length(), out.length() - width);
            if !outer.is_finite() || !positive(*width) || inner < -LINEAR_TOLERANCE || !turn.is_finite() || turn.abs() < 1e-3 || turn.abs() > 20.0 * std::f64::consts::PI {
                return Err(Refusal::NotPositive);
            }
            let each = turn / treads as f64;
            if each.abs() >= std::f64::consts::PI {
                return Err(Refusal::NotPositive);
            }
            let chords = (each.abs() / CHORD_TURN).ceil().max(1.0) as usize;
            let on = |angle: f64, r: f64| *centre + DVec2::from_angle(angle).rotate(out) * (r / outer);
            Ok((0..treads)
                .map(|k| {
                    let along = |i: usize| each * (k as f64 + i as f64 / chords as f64);
                    let mut ring: Vec<DVec2> = (0..=chords).map(|i| on(along(i), outer)).collect();
                    if inner <= LINEAR_TOLERANCE {
                        ring.push(*centre);
                    } else {
                        ring.extend((0..=chords).rev().map(|i| on(along(i), inner)));
                    }
                    (ccw(ring), k + 1, false)
                })
                .collect())
        }
        StairShape::Outline { outline, foot, head } => {
            if outline.len() < 3 || outline.iter().chain([foot, head]).any(|p| !p.is_finite()) {
                return Err(Refusal::NotPositive);
            }
            let dir = (*head - *foot).try_normalize().ok_or(Refusal::ZeroLength)?;
            let going = (*head - *foot).length() / treads as f64;
            if going <= LINEAR_TOLERANCE {
                return Err(Refusal::NotPositive);
            }
            let ring = ccw(outline.clone());
            let n = ring.len();
            let inwards = (0..n).any(|i| (ring[(i + 1) % n] - ring[i]).perp_dot(ring[(i + 2) % n] - ring[(i + 1) % n]) < -LINEAR_TOLERANCE);
            let mut out = Vec::with_capacity(treads);
            for j in 0..treads {
                // what of the outline lies between this tread's two riser lines
                let (lo, hi) = (j as f64 * going, (j + 1) as f64 * going);
                let strips = if inwards { strips(&ring, *foot, dir, [lo, hi]) } else { vec![clip(&clip(&ring, *foot, dir, lo, true), *foot, dir, hi, false)] };
                for strip in strips.into_iter().map(ccw) {
                    let area: f64 = (0..strip.len()).map(|i| strip[i].perp_dot(strip[(i + 1) % strip.len()])).sum::<f64>() / 2.0;
                    if strip.len() >= 3 && area > LINEAR_TOLERANCE * going {
                        out.push((strip, j + 1, false));
                    }
                }
            }
            if out.is_empty() {
                return Err(Refusal::NotPositive);
            }
            Ok(out)
        }
    }
}

/// The parts of `ring`, one that turns inwards, between the lines across `dir` at `between` along
/// it from `origin`. They are cut a tolerance within the lines and then taken onto them, so an
/// edge that lies on a line does not leave two parts hanging together by a thread.
fn strips(ring: &[DVec2], origin: DVec2, dir: DVec2, between: [f64; 2]) -> Vec<Vec<DVec2>> {
    let far = ring.iter().map(|p| p.distance(origin)).fold(1.0, f64::max) * 2.0;
    let corner = |at: f64, side: f64| (origin + dir * at + dir.perp() * (side * far)).to_array();
    let [lo, hi] = [between[0] + LINEAR_TOLERANCE, between[1] - LINEAR_TOLERANCE];
    let strip = vec![vec![vec![corner(lo, -1.0), corner(hi, -1.0), corner(hi, 1.0), corner(lo, 1.0)]]];
    let onto = |p: [f64; 2]| {
        let p = DVec2::from_array(p);
        let at = (p - origin).dot(dir);
        let near = [(lo, between[0]), (hi, between[1])].into_iter().find(|(cut, _)| (at - cut).abs() < LINEAR_TOLERANCE / 2.0);
        near.map_or(p, |(_, line)| p + dir * (line - at))
    };
    let whole = vec![vec![ring.iter().map(|p| p.to_array()).collect::<Vec<_>>()]];
    whole.overlay(&strip, OverlayRule::Intersect, FillRule::EvenOdd).into_iter().filter_map(|shape| shape.into_iter().next()).map(|r| r.into_iter().map(onto).collect()).collect()
}

/// `ring` cut by the line across `dir` at `at` along it from `origin`: what lies past it
/// (`keep_past`) or before it.
pub(super) fn clip(ring: &[DVec2], origin: DVec2, dir: DVec2, at: f64, keep_past: bool) -> Vec<DVec2> {
    let side = |p: DVec2| if keep_past { (p - origin).dot(dir) - at } else { at - (p - origin).dot(dir) };
    let mut out: Vec<DVec2> = Vec::with_capacity(ring.len() + 2);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (da, db) = (side(a), side(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    // points that fell together are one
    out.dedup_by(|a, b| a.distance(*b) <= LINEAR_TOLERANCE);
    if out.len() > 1 && out[0].distance(out[out.len() - 1]) <= LINEAR_TOLERANCE {
        out.pop();
    }
    out
}

/// The convex outline round `points`, anticlockwise.
pub(crate) fn hull(points: &[DVec2]) -> Vec<DVec2> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup_by(|a, b| a.distance(*b) <= LINEAR_TOLERANCE);
    let chain = |points: &mut dyn Iterator<Item = DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for p in points {
            while out.len() >= 2 && (out[out.len() - 1] - out[out.len() - 2]).perp_dot(p - out[out.len() - 1]) <= LINEAR_TOLERANCE * LINEAR_TOLERANCE {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut ring = chain(&mut sorted.iter().copied());
    ring.extend(chain(&mut sorted.iter().rev().copied()));
    ring
}

/// The solids of a stair: a block under every tread, `thickness` thicker than a step is high (so
/// each stands on the one below it), none reaching under the stair's base.
pub fn stair_solids(thickness: f64, base: f64, height: f64, risers: usize, shape: &StairShape) -> Result<Vec<Solid>, Refusal> {
    if !positive(thickness) || !positive(height) || !base.is_finite() {
        return Err(Refusal::NotPositive);
    }
    let rise = height / risers.max(1) as f64;
    let mut solids = Vec::new();
    for (ring, step) in stair_treads(risers, shape)? {
        let top = step as f64 * rise;
        let foot = (top - rise - thickness).max(0.0);
        let axes = Axes::new(DVec3::new(0.0, 0.0, base + foot), DVec3::X, DVec3::Z)?;
        solids.push(Solid::extrude(&Profile::new(ring, Vec::new())?, &axes, top - foot)?);
    }
    // the treads of a spiral stair with a small eye stand on a newel, up to its handrail
    if let StairShape::Spiral { centre, foot, width, .. } = shape {
        let eye = 2.0 * (centre.distance(*foot) - width);
        if eye > LINEAR_TOLERANCE && eye <= NEWEL {
            solids.push(Solid::extrude(&Profile::circle(eye)?, &Axes::new(centre.extend(base), DVec3::X, DVec3::Z)?, height + RAILING_HEIGHT)?);
        }
    }
    Ok(solids)
}
