//! What closes a space in: how much wall there is between it and the other spaces and how much
//! between it and what is no space (the outside air), with the openings in each, and how much of
//! its ceiling and its floor lies against the spaces over and under it and how much not. It is the
//! start of what a calculation of the heat loss asks (see `docs/architecture/services-calculations.md`).

use super::{bound, inside, Bound, Space, STRAIGHT};
use crate::app::kinds::modeller::spaces::{Around, Grounded, Sides, WallSide};
use bim_core::silhouette::covered;
use bim_core::{Model, Shape};
use glam::DVec2;

/// A side of a space this far from the face of a wall still lies on it (metres).
const ON: f64 = 0.02;
/// How far past a wall it is asked what is there (metres).
const PAST: f64 = 0.05;
/// A stretch of wall is looked through at least once in this length (metres).
const EVERY: f64 = 0.25;

/// What stands this much higher or lower still belongs to one storey (metres).
const STOREY: f64 = 1.0;

/// A floor no higher than this over the ground lies on it, a crawl space between them or not;
/// under a higher one the air goes through (metres).
const RAISED: f64 = 0.5;

/// Whether the floor of `space` lies on the ground at `ground`, where no space is under it.
pub(crate) fn on_ground(space: &Space, ground: Option<f64>) -> Option<bool> {
    ground.map(|ground| space.z <= ground + RAISED)
}

/// A box in plan: its lowest and its highest corner.
type Extent = (DVec2, DVec2);

/// A wall with the openings in it: from and to along its axis, and between which heights.
struct Standing {
    id: bim_core::ElementId,
    wall: Bound,
    foot: f64,
    top: f64,
    level: Option<String>,
    /// The wall in plan, over its whole thickness and what is just past it.
    extent: Extent,
    openings: Vec<([f64; 4], Option<bim_core::ElementId>)>,
}

fn standing(model: &Model) -> Vec<Standing> {
    let of = |e: &bim_core::Element| {
        if e.is_boundary() {
            return None;
        }
        let height = match &e.shape {
            Shape::Planar(p) => match p.form {
                bim_core::element::PlanarForm::Wall { height, .. } => height,
                _ => return None,
            },
            Shape::System(s) if !s.lies() => s.height,
            _ => return None,
        };
        let (wall, foot) = bound(&model.grid, e)?;
        let hosted = model.hosted_openings(e);
        let openings = model.openings_of(e.id).into_iter().map(|o| {
            let by = hosted.iter().find(|(_, h)| [h.along - o.along, h.sill - o.sill, h.width - o.width, h.height - o.height].iter().all(|d| d.abs() < ON)).map(|(id, _)| *id);
            ([o.along, o.along + o.width, foot + o.sill, foot + o.sill + o.height], by)
        }).collect();
        let (lo, hi) = extent(&[wall.a, wall.b]);
        let past = wall.reach + 2.0 * PAST;
        Some(Standing { id: e.id, wall, foot, top: foot + height, level: e.level.clone(), extent: (lo - past, hi + past), openings })
    };
    model.iter().filter_map(of).collect()
}

fn shared(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0.0)
}

/// Whether two boxes touch.
fn touch(a: Extent, b: Extent) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

/// The box round `ring`.
fn extent(ring: &[DVec2]) -> Extent {
    ring.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// Whether what is another in `model` than in `before` may change what this module tells.
pub(super) fn changed(model: &Model, before: &Model) -> bool {
    let closes = |e: Option<&bim_core::Element>| e.is_some_and(|e| bound(&model.grid, e).is_some());
    model.grid != before.grid || model.differing(before).into_iter().any(|(now, was)| closes(now) || closes(was))
}

/// The wall in plan.
fn foot_of(wall: &Bound) -> Vec<DVec2> {
    let side = (wall.b - wall.a).normalize_or_zero().perp() * wall.reach;
    vec![wall.a - side, wall.b - side, wall.b + side, wall.a + side]
}

/// How much of `space` lies against the spaces of the storey over it (else under it), and how much
/// against none. The walls of that storey count with its spaces: a wall that divides them makes no
/// strip that is outside.
fn against(space: &Space, reach: Extent, spaces: &[Space], boxes: &[Extent], walls: &[Standing], over: bool) -> [f64; 2] {
    let beyond = |s: &Space| if over { s.z >= space.z + space.height - PAST } else { s.z + s.height <= space.z + PAST };
    let near: Vec<&Space> = spaces.iter().zip(boxes).filter(|(s, b)| beyond(s) && touch(**b, reach) && covered(&space.outline, std::slice::from_ref(&s.outline)) > ON * ON).map(|(s, _)| s).collect();
    let floors = near.iter().map(|s| s.z);
    let Some(floor) = (if over { floors.reduce(f64::min) } else { floors.reduce(f64::max) }) else { return [0.0, space.area] };
    let mut faces: Vec<Vec<DVec2>> = near.iter().filter(|s| (s.z - floor).abs() < STOREY).map(|s| s.outline.clone()).collect();
    faces.extend(walls.iter().filter(|w| (w.foot - floor).abs() < STOREY && touch(w.extent, reach)).map(|w| foot_of(&w.wall)));
    let inner = covered(&space.outline, &faces).min(space.area);
    [inner, space.area - inner]
}

/// A part of the ceiling or the floor of a space: what lies there, and what is behind that.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lid {
    /// The floor, the roof or the system; none where nothing is modelled.
    pub element: Option<bim_core::ElementId>,
    /// The space behind it, by its place in the list; none where there is none.
    pub beyond: Option<usize>,
    /// Its own area: along its slope, not in plan (square metres).
    pub area: f64,
    /// How steep it lies (radians).
    pub slope: f64,
    /// Which way it falls, in plan (of length 1); nothing where it lies flat.
    pub falls: DVec2,
}

/// What lies over space `k` (else under it), part by part. Looked at in points a quarter of a
/// metre apart, as its walls are; a ceiling hung in it is passed over, the floor or the roof over
/// that is meant.
pub(crate) fn lids(model: &Model, spaces: &[Space], k: usize, over: bool) -> Vec<Lid> {
    // (the floor of a room may lie a little over the foot of its walls)
    const SUNK: f64 = 0.3;
    let space = &spaces[k];
    let hung = |id: bim_core::ElementId| matches!(model.get(id).map(|e| &e.shape), Some(Shape::Planar(p)) if matches!(p.form, bim_core::element::PlanarForm::Slab { role: bim_core::element::SlabRole::Ceiling, .. }));
    let beyond = |s: &Space| if over { s.z >= space.z + space.height - PAST } else { s.z + s.height <= space.z + PAST };
    let reach = extent(&space.outline);
    let near: Vec<(usize, &Space)> = spaces.iter().enumerate().filter(|(_, s)| beyond(s) && touch(extent(&s.outline), reach)).collect();
    let storey = near.iter().map(|(_, s)| s.z).reduce(if over { f64::min } else { f64::max });
    // the walls of the storey behind: over those nothing is said, the rest speaks for it
    let walls: Vec<Vec<DVec2>> = storey.map_or_else(Vec::new, |floor| {
        standing(model).iter().filter(|w| (w.foot - floor).abs() < STOREY && touch(w.extent, reach)).map(|w| foot_of(&w.wall)).collect()
    });
    let (lo, hi) = reach;
    let count = ((hi - lo) / EVERY).ceil().max(DVec2::ONE);
    let step = (hi - lo) / count;
    let mut parts: Vec<(Option<bim_core::ElementId>, Option<usize>, f64, usize, DVec2)> = Vec::new();
    for i in 0..count.x as usize {
        for j in 0..count.y as usize {
            let at = lo + step * DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
            if !inside(&space.outline, at) || walls.iter().any(|w| inside(w, at)) {
                continue;
            }
            let faces = model.lying_at(at.extend(space.z), over).into_iter().filter(|(id, z, _)| !hung(*id) && if over { *z > space.z + 1.0 } else { *z <= space.z + SUNK });
            let face = if over { faces.min_by(|a, b| a.1.total_cmp(&b.1)) } else { faces.max_by(|a, b| a.1.total_cmp(&b.1)) };
            let behind = near.iter().filter(|(_, s)| storey.is_some_and(|floor| (s.z - floor).abs() < STOREY)).find(|(_, s)| inside(&s.outline, at)).map(|(k, _)| *k);
            let (id, slope, falls) = face.map_or((None, 0.0, DVec2::ZERO), |(id, _, normal)| {
                let slope = (normal.z.abs() / normal.length()).clamp(0.0, 1.0).acos();
                (Some(id), slope, if slope > 1e-3 { (normal.truncate() * normal.z.signum()).normalize_or_zero() } else { DVec2::ZERO })
            });
            // (the two sides of one roof are two parts)
            match parts.iter_mut().find(|p| p.0 == id && p.1 == behind && (p.2 - slope).abs() < 0.01 && p.4.distance(falls) < 0.05) {
                Some(part) => part.3 += 1,
                None => parts.push((id, behind, slope, 1, falls)),
            }
        }
    }
    let all: usize = parts.iter().map(|p| p.3).sum();
    parts.into_iter().map(|(element, beyond, slope, points, falls)| Lid { element, beyond, area: space.area * points as f64 / all as f64 / slope.cos(), slope, falls }).collect()
}

/// What closes each of `spaces` in at its sides, over its height, and over and under it, the
/// ground round the building lying at `ground` where the project says so.
pub(super) fn around(model: &Model, spaces: &[Space], ground: Option<f64>) -> Vec<Around> {
    if spaces.is_empty() {
        return Vec::new();
    }
    let walls = standing(model);
    let boxes: Vec<Extent> = spaces.iter().map(|s| extent(&s.outline)).collect();
    let of = |(space, reach): (&Space, &Extent)| {
        let near: Vec<&Standing> = walls.iter().filter(|w| touch(w.extent, *reach) && w.level == space.level).collect();
        let mut found = Around { ground: ground.map(|_| Grounded::default()), ..Around::default() };
        let n = space.outline.len();
        let heights = (space.z, space.z + space.height);
        // what of that height lies under the ground
        let sunk = ground.map(|ground| (heights.0, heights.1.min(ground).max(heights.0)));
        for k in 0..n {
            let (p, q) = (space.outline[k], space.outline[(k + 1) % n]);
            let Some(u) = (q - p).try_normalize() else { continue };
            // (the outline runs anticlockwise: outside it is to the right)
            let out = -u.perp();
            for w in &near {
                let Some(way) = (w.wall.b - w.wall.a).try_normalize() else { continue };
                let off = (w.wall.a - p).dot(out);
                if way.perp_dot(u).abs() >= STRAIGHT || off < -ON || off > w.wall.reach + ON {
                    continue;
                }
                // the part of the side it stands along, measured along its own axis
                let on = |at: DVec2| (at - w.wall.a).dot(way);
                let (from, to) = (on(p).min(on(q)).max(0.0), on(p).max(on(q)).min(w.wall.a.distance(w.wall.b)));
                let high = shared(heights, (w.foot, w.top));
                if to - from <= ON || high <= 0.0 {
                    continue;
                }
                let past = |s: f64| w.wall.a + way * s + out * (w.wall.reach + PAST);
                let strip = extent(&[past(from), past(to)]);
                let beyond: Vec<(usize, &Space)> = spaces.iter().zip(&boxes).enumerate().filter(|(_, (s, b))| touch(**b, strip) && s.level == space.level).map(|(k, (s, _))| (k, s)).collect();
                let pieces = ((to - from) / EVERY).ceil().max(1.0) as usize;
                let long = (to - from) / pieces as f64;
                for i in 0..pieces {
                    let (a, b) = (from + long * i as f64, from + long * (i + 1) as f64);
                    let opened = |heights: (f64, f64)| -> f64 { w.openings.iter().map(|(o, _)| shared((a, b), (o[0], o[1])) * shared(heights, (o[2], o[3]))).sum() };
                    let sides = |heights: (f64, f64)| {
                        let open = opened(heights);
                        Sides { wall: (long * shared(heights, (w.foot, w.top)) - open).max(0.0), openings: open }
                    };
                    let whole = sides(heights);
                    let behind = beyond.iter().find(|(_, s)| inside(&s.outline, past((a + b) / 2.0))).map(|(k, _)| *k);
                    let mine = found.walls.iter().position(|f| f.wall == w.id && f.beyond == behind).unwrap_or_else(|| {
                        found.walls.push(WallSide { wall: w.id, beyond: behind, sides: Sides::default(), ground: Sides::default(), out, filled: Vec::new() });
                        found.walls.len() - 1
                    });
                    let under = sunk.filter(|_| behind.is_none()).map(sides).unwrap_or_default();
                    let add = |side: &mut Sides, more: Sides, sign: f64| {
                        side.openings += sign * more.openings;
                        side.wall += sign * more.wall;
                    };
                    add(&mut found.walls[mine].sides, whole, 1.0);
                    add(&mut found.walls[mine].ground, under, 1.0);
                    for (o, by) in &w.openings {
                        let here = shared((a, b), (o[0], o[1])) * shared(heights, (o[2], o[3]));
                        if here > 0.0 {
                            let filled = &mut found.walls[mine].filled;
                            match filled.iter_mut().find(|(one, _)| one == by) {
                                Some(one) => one.1 += here,
                                None => filled.push((*by, here)),
                            }
                        }
                    }
                    add(if behind.is_some() { &mut found.inner } else { &mut found.outer }, whole, 1.0);
                    add(&mut found.outer, under, -1.0);
                    if let Some(grounded) = &mut found.ground {
                        add(&mut grounded.sides, under, 1.0);
                    }
                }
            }
        }
        found.over = against(space, *reach, spaces, &boxes, &walls, true);
        found.under = against(space, *reach, spaces, &boxes, &walls, false);
        if let Some(grounded) = found.ground.as_mut().filter(|_| on_ground(space, ground) == Some(true)) {
            grounded.floor = std::mem::take(&mut found.under[1]);
        }
        found
    };
    spaces.iter().zip(&boxes).map(of).collect()
}

/// What is told of what closes a space in, by the names it has among the properties.
pub(super) fn told(around: &Around) -> Vec<(&'static str, String)> {
    let ground = around.ground.unwrap_or_default();
    [
        ("Walls to outside", around.outer.wall),
        ("Openings to outside", around.outer.openings),
        ("Walls to the ground", ground.sides.wall),
        ("Openings to the ground", ground.sides.openings),
        ("Walls to other spaces", around.inner.wall),
        ("Openings to other spaces", around.inner.openings),
        ("Ceiling to outside", around.over[1]),
        ("Ceiling to other spaces", around.over[0]),
        ("Floor to the ground", ground.floor),
        (if around.ground.is_some() { "Floor to outside" } else { "Floor to the ground or outside" }, around.under[1]),
        ("Floor to other spaces", around.under[0]),
    ]
    .into_iter()
    .filter(|(_, area)| *area > 0.005)
    .map(|(key, area)| (key, format!("{area:.2} m²")))
    .collect()
}
