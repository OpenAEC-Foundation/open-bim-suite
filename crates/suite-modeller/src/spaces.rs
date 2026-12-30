//! Spaces, derived from the walls as in the reference modeller: every region the walls of a level
//! close in is a space, found again whenever it is asked for, so spaces follow the walls and are
//! never drawn by hand.
//!
//! - **How they are found.** The axes of a level's walls and standing systems are cut where they
//!   cross and where one ends on another (within the other's half thickness and 10 mm); what does
//!   not close (a wall's loose end) is left out; each region the rest closes in is a space.
//! - **Its outline** is the region between the walls' inner faces: each side lies half its wall's
//!   thickness inside the axis. Its **area** is that outline's (the net floor area of the room).
//! - **How they show.** A label in the middle of each space, over the 3D view and the floor
//!   plans: its name ("Space 1", numbered per level by where it lies, south-west first) and its
//!   area in m².
//! - Openings count for nothing: a doorway does not open a room, and a door or window standing
//!   between the ends of two walls closes the gap between them. A room open on one side is none.

use crate::app::App;
use crate::document::LabelField;
use crate::labels::LabelsExt;
use crate::structure::StructureExt2;
use bim_core::element::PlanarForm;
use bim_core::{PlanarDef, Shape};
use glam::{DVec2, Mat4, Vec3};
use iced::widget::canvas::{self, Frame};
use iced::{alignment, mouse, Color, Point, Rectangle};

pub(crate) mod air;
pub(crate) mod around;
mod kept;

/// Points this close are one (metres).
const SAME: f64 = 1e-3;
/// A wall's end this far past another's face still ends on it (metres).
const REACH: f64 = 0.01;
/// Two sides whose directions differ less than this (the sine of their angle) run on in one line.
const STRAIGHT: f64 = 0.02;
/// A region narrower than this on average (twice its area over its perimeter, metres) is no
/// space: the cavity of a cavity wall, a slit between two walls.
const NARROW: f64 = 0.25;
/// The labels show over the viewport when the view looks down at least this steeply (radians).
const LOOKING_DOWN: f32 = 1.0;

pub use crate::app::kinds::modeller::spaces::Bound;

/// A space: the region between its walls' inner faces (anticlockwise) and its area.
#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    pub name: String,
    /// The path of its level, when its walls are on one.
    pub level: Option<String>,
    pub outline: Vec<DVec2>,
    pub area: f64,
    /// The height of its floor (scene coordinates), and how high it is from there: up to the
    /// ceiling, the floor or the roof over its middle, or as high as a room is taken to be.
    pub z: f64,
    pub height: f64,
    /// What the air terminals in it bring in and take out, where any says how much.
    pub air: Option<RoomAir>,
    /// The air it is said to need.
    pub needs: AirNeeded,
    /// The zone it is said to be in (empty: none), and how many people it is for.
    pub zone: String,
    pub people: Option<f64>,
    /// What it is said to be for (empty: not said); that says what it needs where nothing is typed.
    pub usage: String,
    /// The temperature asked for in it (degrees Celsius), and whether it is not heated at all.
    pub temperature: Option<f64>,
    pub unheated: bool,
}

use bim_nl::air::RoomUse;
pub use crate::app::kinds::modeller::spaces::{AirNeeded, AirWay, Around, Regions, Room, RoomAir, SpaceField};

impl Space {
    /// The middle of its corners; of a room with a corner in it that lies outside, a point inside.
    pub fn middle(&self) -> DVec2 {
        let mean = self.outline.iter().sum::<DVec2>() / self.outline.len().max(1) as f64;
        if inside(&self.outline, mean) { mean } else { within(&self.outline) }
    }

    /// Whether it stands on the level at path `level`.
    pub fn on(&self, level: &str) -> bool {
        self.level.as_deref().is_none_or(|l| l == level)
    }

    /// As the rules of a drawing set see it (`level`: the name of its level).
    pub fn described(&self, level: Option<&str>) -> bim_library::annotate::Described {
        let props = [("Area", Some(format!("{:.2} m²", self.area))), ("Level", level.map(str::to_string))];
        bim_library::annotate::Described { class: "IfcSpace".into(), name: self.name.clone(), props: props.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect(), ..Default::default() }
    }

    /// What `field` says of it (`level`: the name of its level).
    pub fn says(&self, field: LabelField, level: Option<&str>) -> Option<String> {
        match field {
            LabelField::Name => Some(self.name.clone()),
            LabelField::Area => Some(format!("{:.2} m²", self.area)),
            LabelField::Class => Some("IfcSpace".into()),
            LabelField::Level => level.map(str::to_string),
            LabelField::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// What a plan calls the text of each of its `spaces` to keep where that was dragged: its name,
/// and of the rooms that share one the second and those after it a number too.
fn tag_keys(spaces: &[&Space]) -> Vec<String> {
    spaces.iter().enumerate().map(|(k, s)| match spaces[..k].iter().filter(|o| o.name == s.name).count() {
        0 => format!("space.{}", s.name),
        n => format!("space.{}#{}", s.name, n + 1),
    }).collect()
}


pub use bim_core::predicates::even_odd as inside;

/// A point surely inside `ring`: the middle of one of its ears (its corners' middle may lie
/// outside an L).
fn within(ring: &[DVec2]) -> DVec2 {
    let flat: Vec<f64> = ring.iter().flat_map(|p| [p.x, p.y]).collect();
    match earcutr::earcut(&flat, &[], 2).unwrap_or_default().chunks_exact(3).next() {
        Some(t) => (ring[t[0]] + ring[t[1]] + ring[t[2]]) / 3.0,
        None => ring.iter().sum::<DVec2>() / ring.len().max(1) as f64,
    }
}

impl Space {
    /// The space as an upright section along `from`-`to` cuts it, in the coordinates of its
    /// drawing (along the line, up): one for each stretch of the line that lies in it.
    pub fn cut_along(&self, from: DVec2, to: DVec2) -> Vec<Space> {
        let long = from.distance(to);
        let Some(way) = (to - from).try_normalize() else { return Vec::new() };
        // where the line crosses its outline
        let mut met = vec![0.0, long];
        for (k, a) in self.outline.iter().enumerate() {
            let b = self.outline[(k + 1) % self.outline.len()];
            let (off_a, off_b) = (way.perp_dot(*a - from), way.perp_dot(b - from));
            if (off_a > 0.0) != (off_b > 0.0) {
                met.push((*a + (b - *a) * (off_a / (off_a - off_b)) - from).dot(way));
            }
        }
        met.retain(|t| *t >= 0.0 && *t <= long);
        met.sort_by(f64::total_cmp);
        let stretches = met.windows(2).filter(|t| t[1] - t[0] > SAME && inside(&self.outline, from + way * ((t[0] + t[1]) / 2.0)));
        let cut = |t: &[f64]| vec![DVec2::new(t[0], self.z), DVec2::new(t[1], self.z), DVec2::new(t[1], self.z + self.height), DVec2::new(t[0], self.z + self.height)];
        stretches.map(|t| Space { outline: cut(t), ..self.clone() }).collect()
    }
}

/// The layer the spaces stand on in the model shown: switched off until asked for.
pub const SPACE_LAYER: &str = "IfcSpace";
/// Where the ids of the spaces start in the model shown: far above those of modelled elements.
pub const SPACE_IDS: u64 = 1 << 40;
/// How high a space is taken to be when nothing lies over it.
pub const SPACE_HEIGHT: f64 = 2.6;

/// The spaces as elements of the model shown: each a body from its floor up, with its name, its
/// level, its area and what follows from it. They are made from the walls again after every
/// change and so are no elements of the modelled project; a file says them as IfcSpace.
pub fn space_layer(spaces: &[Space], sides: &[Around], levels: &[(String, String)]) -> Option<crate::model::Layer> {
    if spaces.is_empty() {
        return None;
    }
    let mut layer = crate::model::Layer { name: SPACE_LAYER.into(), color: [0.62, 0.78, 0.90], hidden: true, ..Default::default() };
    for (k, s) in spaces.iter().enumerate() {
        let first = layer.indices.len() as u32;
        let n = s.outline.len();
        let flat: Vec<f64> = s.outline.iter().flat_map(|p| [p.x, p.y]).collect();
        let corners = earcutr::earcut(&flat, &[], 2).unwrap_or_default();
        let (low, high) = (s.z, s.z + s.height);
        // its floor (seen from below) and its ceiling
        for (z, up) in [(low, false), (high, true)] {
            let base = (layer.positions.len() / 3) as u32;
            for p in &s.outline {
                layer.positions.extend([p.x as f32, p.y as f32, z as f32]);
                layer.normals.extend([0.0, 0.0, if up { 1.0 } else { -1.0 }]);
            }
            for t in corners.chunks_exact(3) {
                let (a, b, c) = (t[0] as u32 + base, t[1] as u32 + base, t[2] as u32 + base);
                // the outline runs anticlockwise; whichever way the ears came, the face looks out
                let turn = (s.outline[t[1]] - s.outline[t[0]]).perp_dot(s.outline[t[2]] - s.outline[t[0]]) > 0.0;
                layer.indices.extend(if turn == up { [a, b, c] } else { [a, c, b] });
            }
        }
        // its sides, each looking out
        for i in 0..n {
            let (a, b) = (s.outline[i], s.outline[(i + 1) % n]);
            let out = (b - a).normalize_or_zero();
            let normal = [out.y as f32, -out.x as f32, 0.0];
            let base = (layer.positions.len() / 3) as u32;
            for (p, z) in [(a, low), (b, low), (b, high), (a, high)] {
                layer.positions.extend([p.x as f32, p.y as f32, z as f32]);
                layer.normals.extend(normal);
            }
            layer.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let id = SPACE_IDS + k as u64;
        layer.elements.push((id, first, layer.indices.len() as u32 - first));
        let perimeter: f64 = (0..n).map(|i| (s.outline[(i + 1) % n] - s.outline[i]).length()).sum();
        let mut props = serde_json::Map::new();
        let mut put = |key: &str, value: String| {
            props.insert(key.into(), serde_json::Value::String(value));
        };
        put("Name", s.name.clone());
        put("class", SPACE_LAYER.into());
        if let Some(name) = s.level.as_deref().and_then(|path| levels.iter().find(|(p, _)| p == path)).map(|(_, name)| name) {
            put("level", name.clone());
        }
        put("Area", format!("{:.2} m²", s.area));
        put("Perimeter", crate::document::metres_text(perimeter, 3));
        put("Height", crate::document::metres_text(s.height, 3));
        put("Volume", format!("{:.2} m³", s.area * s.height));
        for (key, value) in sides.get(k).map(|a| around::told(a)).unwrap_or_default() {
            put(key, value);
        }
        for (key, value) in s.air.map(|air| air::told(air, s.area)).unwrap_or_default() {
            put(key, value);
        }
        for (key, value) in air::told_needed(s.needs, s.air) {
            put(key, value);
        }
        if let Some(usage) = RoomUse::of_key(&s.usage) {
            let each = usage.per_person().map_or(String::new(), |v| format!(" ({v} dm³/s p.p.)"));
            put("Air needed by", format!("{}{each}", bim_nl::air::SOURCE));
        }
        if let Some(people) = s.people {
            put("Occupancy", people.to_string());
        }
        if s.unheated {
            put("Heated", "no".into());
        } else if let Some(temperature) = s.temperature {
            put("Temperature", format!("{temperature} °C"));
        }
        for (key, value) in air::told_of_zone(spaces, &s.zone) {
            put(key, value);
        }
        // made from the walls: a file says it, and the modelled project makes it again
        put(crate::export::ifcx::DERIVED, "space".into());
        layer.props.push((id, serde_json::Value::Object(props).to_string()));
    }
    Some(layer)
}

/// The air a room of `area` square metres needs by what it is said to be for.
fn asked(said: Option<&Room>, area: f64) -> AirNeeded {
    let Some(needed) = said.and_then(|r| RoomUse::of_key(&r.usage)?.needed(area, r.people)) else { return AirNeeded::default() };
    if needed.out { AirNeeded { supply: None, extract: Some(needed.hourly) } } else { AirNeeded { supply: Some(needed.hourly), extract: None } }
}

/// What a room is called by what it is for.
fn usage_name(room: RoomUse, l: openaec_ui::Language) -> &'static str {
    match room {
        RoomUse::Area => l.text("woning: verblijfsgebied", "dwelling: living area"),
        RoomUse::Room => l.text("woning: verblijfsruimte", "dwelling: room in a living area"),
        RoomUse::Cooking => l.text("woning: met kooktoestel", "dwelling: with a cooking appliance"),
        RoomUse::Toilet => l.text("toiletruimte", "toilet"),
        RoomUse::Bathroom => l.text("badruimte", "bathroom"),
        RoomUse::Office => l.text("kantoor", "office"),
        RoomUse::Teaching => l.text("onderwijs", "teaching"),
        RoomUse::Childcare => l.text("kinderopvang", "childcare"),
        RoomUse::Gathering => l.text("bijeenkomst", "gathering"),
        RoomUse::Drinking => l.text("bijeenkomst met alcohol", "gathering with alcohol"),
        RoomUse::Shop => l.text("winkel", "shop"),
        RoomUse::Sport => l.text("sporten", "sports"),
        RoomUse::Industry => l.text("industrie", "industry"),
        RoomUse::Ward => l.text("zorg, met bedden", "healthcare with beds"),
        RoomUse::Care => l.text("zorg, zonder bedden", "healthcare without beds"),
        RoomUse::Lodging => l.text("logies", "lodging"),
        RoomUse::Cell => l.text("cel", "prison cell"),
        RoomUse::Prison => l.text("cellengebouw, buiten de cel", "prison, outside the cells"),
    }
}

/// The area inside a ring, above zero when it runs anticlockwise.
pub fn signed_area(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    (0..n).map(|k| ring[k].perp_dot(ring[(k + 1) % n])).sum::<f64>() / 2.0
}

/// The size of the cells walls are found by (metres), and the most cells one may lie in.
const CELL: f64 = 4.0;
const MOST_CELLS: i64 = 1024;

/// Boxes found by where they lie, so what is near one is found without a look at all of them.
#[derive(Default)]
struct Near {
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
    /// Those too large for the cells: near everything.
    large: Vec<usize>,
}

impl Near {
    fn cell(p: DVec2) -> (i64, i64) {
        ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64)
    }

    /// The cells the box from `lo` to `hi` lies in; `None` when they are too many.
    fn cells(lo: DVec2, hi: DVec2) -> Option<impl Iterator<Item = (i64, i64)>> {
        let ((x0, y0), (x1, y1)) = (Self::cell(lo), Self::cell(hi));
        let few = lo.is_finite() && hi.is_finite() && x1.saturating_sub(x0).saturating_add(1).saturating_mul(y1.saturating_sub(y0).saturating_add(1)) <= MOST_CELLS;
        few.then(|| (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y))))
    }

    /// Box `k`, reaching from `a` to `b` and `margin` further on every side.
    fn put(&mut self, k: usize, a: DVec2, b: DVec2, margin: f64) {
        match Self::cells(a.min(b) - margin, a.max(b) + margin) {
            Some(cells) => cells.for_each(|c| self.cells.entry(c).or_default().push(k)),
            None => self.large.push(k),
        }
    }

    /// The first box after `after` that may lie at `p`.
    fn next_at(&self, p: DVec2, after: Option<usize>) -> Option<usize> {
        let first = |ids: &[usize]| ids.get(after.map_or(0, |a| ids.partition_point(|k| *k <= a))).copied();
        let here = self.cells.get(&Self::cell(p)).and_then(|ids| first(ids));
        here.into_iter().chain(first(&self.large)).min()
    }

    /// The boxes after `k`, of `count`, that may meet the box from `a` to `b`, in order.
    fn after(&self, k: usize, a: DVec2, b: DVec2, margin: f64, count: usize) -> Vec<usize> {
        let Some(cells) = Self::cells(a.min(b) - margin, a.max(b) + margin) else { return (k + 1..count).collect() };
        let mut ids: Vec<usize> = cells.filter_map(|c| self.cells.get(&c)).flatten().chain(&self.large).copied().filter(|j| *j > k).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// The regions `bounds` close in: each the corners of a region between the walls' inner faces,
/// anticlockwise.
pub fn regions(bounds: &[Bound]) -> Vec<Vec<DVec2>> {
    // where each axis is cut: its own ends, where another ends on it, and where another crosses it
    let mut ends: Vec<(DVec2, DVec2)> = bounds.iter().map(|w| (w.a, w.b)).collect();
    let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; bounds.len()];
    // (a wall is looked for by where it lies: ten thousand walls are not each laid beside ten
    // thousand others)
    let mut near = Near::default();
    for (j, w) in bounds.iter().enumerate() {
        near.put(j, w.a, w.b, w.reach + REACH + SAME);
    }
    for i in 0..bounds.len() {
        // an end of wall i that lies on wall j, between its ends: it ends there, and is looked
        // for from there on
        for end in 0..2 {
            let mut last = None;
            loop {
                let p = if end == 0 { ends[i].0 } else { ends[i].1 };
                let Some(j) = near.next_at(p, last) else { break };
                last = Some(j);
                let (c, d) = (bounds[j].a, bounds[j].b);
                let r = d - c;
                let length = r.length();
                if i == j || length < SAME {
                    continue;
                }
                let t = (p - c).dot(r) / (length * length);
                let foot = c + r * t;
                if t * length > SAME && (1.0 - t) * length > SAME && foot.distance(p) <= bounds[j].reach + REACH {
                    if end == 0 {
                        ends[i].0 = foot;
                    } else {
                        ends[i].1 = foot;
                    }
                    cuts[j].push(t);
                }
            }
        }
    }
    let mut near = Near::default();
    for (j, (a, b)) in ends.iter().enumerate() {
        near.put(j, *a, *b, SAME);
    }
    for i in 0..bounds.len() {
        for j in near.after(i, ends[i].0, ends[i].1, SAME, bounds.len()) {
            let ((a, b), (c, d)) = (ends[i], ends[j]);
            let (r, s) = (b - a, d - c);
            let denom = r.perp_dot(s);
            if denom.abs() < 1e-9 * r.length() * s.length() {
                continue;
            }
            let (t, u) = ((c - a).perp_dot(s) / denom, (c - a).perp_dot(r) / denom);
            if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 {
                cuts[i].push(t);
                cuts[j].push(u);
            }
        }
    }
    // the points, each once, and the stretches between them with their wall's half thickness
    let mut points: Vec<DVec2> = Vec::new();
    // (by cells twice as large as points may lie apart and be one: those beside a point's own
    // cell hold every point it may be)
    let mut placed: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    let mut node = |p: DVec2| {
        let (x, y) = ((p.x / (SAME * 20.0)).floor() as i64, (p.y / (SAME * 20.0)).floor() as i64);
        let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy))));
        let there = around.filter_map(|c| placed.get(&c)).flatten().copied().filter(|k| points[*k].distance(p) <= SAME * 10.0).min();
        there.unwrap_or_else(|| {
            points.push(p);
            placed.entry((x, y)).or_default().push(points.len() - 1);
            points.len() - 1
        })
    };
    let mut edges: Vec<(usize, usize, f64)> = Vec::new();
    let mut joined: std::collections::HashSet<(usize, usize)> = Default::default();
    for (i, cut) in cuts.iter_mut().enumerate() {
        cut.sort_by(f64::total_cmp);
        let (a, b) = ends[i];
        let along: Vec<usize> = cut.iter().map(|t| node(a + (b - a) * *t)).collect();
        for pair in along.windows(2) {
            if pair[0] != pair[1] && joined.insert((pair[0].min(pair[1]), pair[0].max(pair[1]))) {
                edges.push((pair[0], pair[1], bounds[i].half));
            }
        }
    }
    // what ends loose closes nothing in
    // (how many stretches meet at each point is kept, not counted again for every stretch: a
    // storey of some hundreds of walls is searched in a moment)
    let mut degree = vec![0usize; points.len()];
    for e in &edges {
        degree[e.0] += 1;
        degree[e.1] += 1;
    }
    let mut kept = vec![true; edges.len()];
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
    for (k, e) in edges.iter().enumerate() {
        at[e.0].push(k);
        at[e.1].push(k);
    }
    // (a stretch taken away may leave the next one loose: it is followed from there)
    let mut loose: Vec<usize> = (0..points.len()).filter(|p| degree[*p] == 1).collect();
    while let Some(p) = loose.pop() {
        for &k in &at[p] {
            if std::mem::replace(&mut kept[k], false) {
                for q in [edges[k].0, edges[k].1] {
                    degree[q] -= 1;
                    if q != p && degree[q] == 1 {
                        loose.push(q);
                    }
                }
            }
        }
    }
    let mut kept = kept.into_iter();
    edges.retain(|_| kept.next().unwrap_or(true));
    // each stretch walked both ways; at its head the walk turns to the next stretch clockwise, so
    // a region is walked with its inside on the left
    let halves: Vec<(usize, usize, f64)> = edges.iter().flat_map(|e| [(e.0, e.1, e.2), (e.1, e.0, e.2)]).collect();
    let mut leaving: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
    for (k, h) in halves.iter().enumerate() {
        leaving[h.0].push(k);
    }
    let angle = |h: &(usize, usize, f64)| {
        let d = points[h.1] - points[h.0];
        d.y.atan2(d.x)
    };
    let next = |h: usize| -> usize {
        let (from, at, _) = halves[h];
        let back = angle(&(at, from, 0.0));
        // the outgoing stretch at the smallest turn clockwise from the way back
        leaving[at]
            .iter()
            .copied()
            .filter(|k| halves[*k].1 != from)
            .min_by(|x, y| {
                let turn = |k: usize| (back - angle(&halves[k])).rem_euclid(std::f64::consts::TAU);
                turn(*x).total_cmp(&turn(*y))
            })
            .unwrap_or(h ^ 1)
    };
    let mut walked = vec![false; halves.len()];
    // each region found: the ring of its walls' axes and the outline between their inner faces
    let mut found: Vec<(Vec<DVec2>, Vec<DVec2>)> = Vec::new();
    for start in 0..halves.len() {
        if walked[start] {
            continue;
        }
        let (mut ring, mut thick, mut h) = (Vec::new(), Vec::new(), start);
        while !walked[h] {
            walked[h] = true;
            ring.push(points[halves[h].0]);
            thick.push(halves[h].2);
            h = next(h);
        }
        if h != start || ring.len() < 3 || signed_area(&ring) <= SAME {
            continue;
        }
        // each side half its wall's thickness in: the corners where the inner faces meet
        let n = ring.len();
        let side = |k: usize| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let inward = (b - a).normalize_or_zero().perp() * thick[k];
            (a + inward, b + inward)
        };
        // where two sides run on in one line (a thin wall going on as a thick one) their inner
        // faces do not cross: the outline steps from the one face to the other there
        let inner: Vec<DVec2> = (0..n)
            .flat_map(|k| {
                let ((a, b), (c, d)) = (side((k + n - 1) % n), side(k));
                let (r, s) = ((b - a).normalize_or_zero(), (d - c).normalize_or_zero());
                if r.perp_dot(s).abs() < STRAIGHT {
                    return if b.distance(c) <= SAME { vec![c] } else { vec![b, c] };
                }
                vec![crate::grips::crossing(a, b, c, d).unwrap_or(c)]
            })
            .collect();
        if signed_area(&inner) > SAME {
            found.push((ring, inner));
        }
    }
    // a cavity between two leaves or a slit between two walls is no room: what is narrow goes.
    // A region that lies around others (the cavity round the inner leaf of a house) is as wide
    // as what is left of it between them
    let around = |ring: &[DVec2]| (0..ring.len()).map(|k| ring[k].distance(ring[(k + 1) % ring.len()])).sum::<f64>();
    // each ring's box and area, and the rings by where their first corner lies: only those with
    // theirs in the box of a ring may lie in it
    let boxes: Vec<(DVec2, DVec2, f64)> = found.iter().map(|(ring, _)| (ring.iter().copied().fold(DVec2::INFINITY, DVec2::min) - SAME * 10.0, ring.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max) + SAME * 10.0, signed_area(ring))).collect();
    let mut by_x: Vec<usize> = (0..found.len()).collect();
    by_x.sort_by(|a, b| found[*a].0[0].x.total_cmp(&found[*b].0[0].x));
    let holds = |k: usize, j: usize| {
        let ((lo, hi, area), other) = (boxes[k], boxes[j]);
        // (both boxes are larger by the same)
        other.2 < area && other.0.cmpge(lo - SAME * 10.0).all() && other.1.cmple(hi + SAME * 10.0).all() && {
            let outer = &found[k].0;
            found[j].0.iter().all(|p| inside(outer, *p) || outer.iter().any(|q| q.distance(*p) <= SAME * 10.0))
        }
    };
    (0..found.len())
        .filter(|&k| {
            let inner = &found[k].1;
            let within: Vec<usize> = {
                let (lo, hi, _) = boxes[k];
                let from = by_x.partition_point(|j| found[*j].0[0].x < lo.x);
                let mut within: Vec<usize> = by_x[from..].iter().copied().take_while(|j| found[*j].0[0].x <= hi.x).filter(|&j| j != k && holds(k, j)).collect();
                within.sort_unstable();
                within
            };
            // those lying in another of them are counted with it
            let islands = within.iter().filter(|&&j| !within.iter().any(|&i| i != j && holds(i, j)));
            let (mut area, mut edge) = (signed_area(inner), around(inner));
            for &j in islands {
                area -= signed_area(&found[j].0);
                edge += around(&found[j].0);
            }
            2.0 * area >= NARROW * edge
        })
        .map(|k| found[k].1.clone())
        .collect()
}

/// The point `ring` balances on, where a slope over it is as high as it is on average; of one that
/// does not lie over that point, a point inside.
fn balance(ring: &[DVec2]) -> DVec2 {
    let mean = middle(ring);
    let (mut sum, mut twice) = (DVec2::ZERO, 0.0);
    for (k, a) in ring.iter().enumerate() {
        let (a, b) = (*a - mean, ring[(k + 1) % ring.len()] - mean);
        let part = a.perp_dot(b);
        sum += (a + b) / 3.0 * part;
        twice += part;
    }
    let at = if twice.abs() > 1e-12 { mean + sum / twice } else { mean };
    if inside(ring, at) { at } else { within(ring) }
}

/// The middle of the corners of `ring`.
fn middle(ring: &[DVec2]) -> DVec2 {
    ring.iter().sum::<DVec2>() / ring.len() as f64
}

/// `e` as it closes a room in, in project coordinates, with the height of its foot: a wall, a
/// standing system, a door or a window.
pub(crate) fn bound(grid: &bim_core::TileGrid, e: &bim_core::Element) -> Option<(Bound, f64)> {
    let mut reach = 0.0_f64;
    let (a, b, base, half) = match &e.shape {
        Shape::Planar(p @ PlanarDef { form: PlanarForm::Wall { start, end, base, .. }, .. }) => (*start, *end, *base, p.total_thickness() / 2.0),
        Shape::System(s) if !s.lies() => {
            let layers = s.system_type.iter().flat_map(|t| &t.layers);
            reach = layers.map(|l| l.offset.abs() + l.depth() / 2.0).fold(0.0, f64::max);
            (s.start, s.end, s.base, s.member.max_element() / 2.0)
        }
        // a door or a window closes the gap it stands in as a wall does: one placed
        // between the ends of two walls (and not in a wall) does not leave the room open
        Shape::Point(bim_core::PointDef { at, rotation, size, opening: Some(_), .. }) => {
            let along = DVec2::from_angle(*rotation) * (size.x / 2.0);
            (at.truncate() - along, at.truncate() + along, at.z, size.y / 2.0)
        }
        _ => return None,
    };
    let origin = grid.origin(e.tile);
    Some((Bound { a: a + origin.truncate(), b: b + origin.truncate(), half, reach: reach.max(half) }, base + origin.z))
}

#[easy_ext::ext(SpacesExt)]
pub impl App {
    /// The regions the modelled walls close in, level by level, each level's from the south-west.
    fn closed_in(&self) -> std::cell::Ref<'_, [Regions]> {
        kept::follow(&mut self.modeller.closed_in.borrow_mut(), &self.modeller.model);
        std::cell::Ref::map(self.modeller.closed_in.borrow(), |closed| &closed.regions[..])
    }

    /// The spaces the modelled walls close in, level by level, each level's numbered from the
    /// south-west.
    fn spaces(&self) -> Vec<Space> {
        let mut out = Vec::new();
        drop(self.closed_in());
        let closed = self.modeller.closed_in.borrow();
        for ((level, z, found), free) in closed.regions.iter().zip(&closed.free) {
            for (k, (outline, free)) in found.iter().zip(free).enumerate() {
                let area = signed_area(outline);
                // the name given to it, else what a space is called and its number
                let said = self.modeller.rooms.iter().find(|r| r.level == *level && inside(outline, DVec2::from_array(r.at)));
                let given = said.map(|r| r.name.clone()).filter(|name| !name.is_empty());
                let name = given.unwrap_or_else(|| format!("{} {}", if self.modeller.space_word.is_empty() { "Space" } else { self.modeller.space_word }, k + 1));
                out.push(Space { name, level: level.clone(), outline: outline.clone(), area, z: *z, height: free.unwrap_or(SPACE_HEIGHT), air: None, needs: said.map_or_else(AirNeeded::default, |r| r.needs).or(asked(said, area)), zone: said.map_or_else(String::new, |r| r.zone.clone()), people: said.and_then(|r| r.people), usage: said.map_or_else(String::new, |r| r.usage.clone()), temperature: said.and_then(|r| r.temperature), unheated: said.is_some_and(|r| r.unheated) });
            }
        }
        air::say(&self.modeller.model, &mut out);
        out
    }

    /// What the air terminals in each space bring in and take out; empty where none says how much.
    fn air_of_spaces(&self) -> Vec<Option<RoomAir>> {
        if air::any(&self.modeller.model) { self.spaces().into_iter().map(|s| s.air).collect() } else { Vec::new() }
    }

    /// How much wall and opening each space has at its sides, as it was while nothing that closes
    /// a room in is another.
    fn sides_of_spaces(&self) -> Vec<Around> {
        let kept = self.modeller.kept.spaces.as_ref().filter(|kept| kept.of == *self.closed_in() && kept.free == self.modeller.closed_in.borrow().free && kept.ground == self.document.ground_height() && !around::changed(&self.modeller.model, &kept.model));
        kept.map_or_else(|| around::around(&self.modeller.model, &self.spaces(), self.document.ground_height()), |kept| kept.sides.clone())
    }

    /// The rooms as another program takes them: how large each is, and what closes it in. Each wall
    /// at its sides is there with what is behind it (the room, or nothing: outside), its area without
    /// its openings, the area of those, and the resistance to heat of its layers where the library
    /// says how all of them conduct; its ceiling and its floor the same, part by part, with how steep
    /// each lies (degrees). Where the project says how high the ground is, each says how much of it
    /// lies against that.
    fn rooms_said(&self) -> serde_json::Value {
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        let resistance = |id: bim_core::ElementId| {
            let bim_core::Shape::Planar(p) = &self.modeller.model.get(id)?.shape else { return None };
            let build = p.build_up.as_ref()?;
            build.layers.iter().map(|layer| self.library.physics(&layer.material).and_then(|(physics, _)| physics.resistance(layer.thickness))).sum::<Option<f64>>().map(round)
        };
        let level = |path: &Option<String>| path.as_deref().and_then(|l| self.document.level(l)).map(|l| l.name.clone());
        let id = |k: usize| SPACE_IDS + k as u64;
        let spaces = self.spaces();
        let ground = self.document.ground_height();
        spaces
            .iter()
            .zip(self.sides_of_spaces())
            .enumerate()
            .map(|(k, (s, around))| {
                let walls: Vec<serde_json::Value> = around
                    .walls
                    .iter()
                    .map(|w| serde_json::json!({ "element": w.wall.0, "beyond": w.beyond.map(id), "wall": round(w.sides.wall), "openings": round(w.sides.openings), "ground": ground.map(|_| round(w.ground.wall + w.ground.openings)), "resistance": resistance(w.wall) }))
                    .collect();
                let lids = |over: bool| -> Vec<serde_json::Value> {
                    let grounded = |lid: &around::Lid| around::on_ground(s, ground).map(|on| if on && !over && lid.beyond.is_none() { round(lid.area) } else { 0.0 });
                    let said = |lid: around::Lid| serde_json::json!({
                        "element": lid.element.map(|e| e.0), "beyond": lid.beyond.map(id), "area": round(lid.area), "slope": round(lid.slope.to_degrees()), "ground": grounded(&lid), "resistance": lid.element.and_then(resistance),
                    });
                    around::lids(&self.modeller.model, &spaces, k, over).into_iter().map(said).collect()
                };
                serde_json::json!({
                    "id": id(k), "name": s.name, "level": level(&s.level), "area": round(s.area), "height": round(s.height), "volume": round(s.area * s.height),
                    "walls": walls, "ceiling": lids(true), "floor": lids(false),
                })
            })
            .collect()
    }

    /// The one space selected: its place in the list.
    fn selected_space(&self) -> Option<usize> {
        let (model, shown) = (self.model.as_ref()?, self.modeller.shown?);
        let entry = self.models.iter().position(|e| e.model.id == shown)?;
        let entry = if self.models.len() == 1 { 0 } else { entry as u32 };
        let [crate::selection::Pickable::Element(id)] = self.sel.items()[..] else { return None };
        let key = model.element_key(id);
        (key.model == entry && key.source >= SPACE_IDS).then(|| (key.source - SPACE_IDS) as usize)
    }

    /// Selects space `k` alone.
    fn select_space(&mut self, k: usize) {
        let Some(scene) = self.model.clone() else { return };
        let entry = if self.models.len() == 1 { 0 } else { self.models.iter().position(|e| Some(e.model.id) == self.modeller.shown).unwrap_or(0) as u32 };
        let key = crate::model::ElementKey { model: entry, source: SPACE_IDS + k as u64 };
        self.pick_grid(None);
        self.sel.set(scene.element_with_key(key).map(crate::selection::Pickable::Element));
        self.selection_changed();
    }

    /// The name or the area of a room clicked on a plan: the room is selected with it. A floor
    /// under the rooms takes every click beside those two.
    fn select_space_of_text(&mut self) {
        let Some(crate::app::drawings::marks::MarkPick::Note(text)) = self.mark_pick else { return };
        let Some(view) = self.shown_view() else { return };
        let (Some(plan), Some(key)) = (self.document.plan(view), self.document.text_key(view, text).filter(|key| key.starts_with("space."))) else { return };
        let spaces = self.spaces();
        let (places, here): (Vec<usize>, Vec<&Space>) = spaces.iter().enumerate().filter(|(_, s)| s.on(&plan.level)).unzip();
        let Some(k) = tag_keys(&here).iter().position(|of| of == key).map(|k| places[k]) else { return };
        let pick = self.mark_pick;
        self.select_space(k);
        self.mark_pick = pick;
    }

    /// Gives space `k` a name of its own; an empty one gives it its number back.
    fn name_space(&mut self, k: usize, name: &str) {
        let before = self.spaces();
        let Some(space) = before.get(k) else { return };
        self.say_of_space(space, |room| room.name = name.trim().to_string());
        // where its text was dragged on a plan goes with the name
        let after = self.spaces();
        self.document.rename_plan_tags(|plan| {
            let keys = |all: &[Space]| tag_keys(&all.iter().filter(|s| s.on(&plan.level)).collect::<Vec<_>>());
            keys(&before).into_iter().zip(keys(&after)).collect()
        });
        self.show_modelled();
    }

    /// Changes what is said of `space`; when that leaves nothing said, it is let go.
    fn say_of_space(&mut self, space: &Space, change: impl FnOnce(&mut Room)) {
        let rooms = &mut self.modeller.rooms;
        let of = |r: &Room| r.level == space.level && inside(&space.outline, DVec2::from_array(r.at));
        let mut room = rooms.iter().find(|r| of(r)).cloned().unwrap_or_else(|| Room { level: space.level.clone(), at: within(&space.outline).to_array(), ..Room::default() });
        change(&mut room);
        rooms.retain(|r| !of(r));
        if !room.is_silent() {
            rooms.push(room);
        }
        self.modeller.touched = true;
    }

    /// The air typed that the space selected needs, one way (cubic metres an hour): in use at
    /// once; nothing typed: it is not said.
    fn type_space_air(&mut self, way: AirWay, typed: String) {
        let Some(k) = self.selected_space() else { return };
        // (typed in the field of another space it is a step of its own)
        if self.modeller.air_typing.as_ref().is_none_or(|(of, one, _)| (*of, *one) != (k, way)) {
            self.end_typing();
        }
        let hourly = crate::element_props::number(&typed).filter(|v| *v >= 0.0);
        let before = self.spaces();
        let Some(space) = before.get(k) else { return };
        let mut needs = space.needs;
        if hourly.is_some() || typed.trim().is_empty() {
            match way {
                AirWay::In => needs.supply = hourly,
                AirWay::Out => needs.extract = hourly,
            }
        }
        if needs != space.needs {
            self.say_of_space(space, |room| match way {
                AirWay::In => room.needs.supply = needs.supply,
                AirWay::Out => room.needs.extract = needs.extract,
            });
            self.show_modelled();
            // the model shown was made again: the space is selected in it as it was
            self.select_space(k);
        }
        self.modeller.air_typing = Some((k, way, typed));
    }

    /// The zone, the number of people or the temperature typed for the space selected: in use at once; nothing
    /// typed: it is not said.
    fn type_space_said(&mut self, field: SpaceField, typed: String) {
        let Some(k) = self.selected_space() else { return };
        // (typed in the field of another space it is a step of its own)
        if self.modeller.zone_typing.as_ref().is_none_or(|(of, one, _)| (*of, *one) != (k, field)) {
            self.end_typing();
        }
        let before = self.spaces();
        let Some(space) = before.get(k) else { return };
        let (mut zone, mut people, mut temperature) = (space.zone.clone(), space.people, space.temperature);
        match field {
            SpaceField::Zone => zone = typed.trim().to_string(),
            SpaceField::People => {
                let number = crate::element_props::number(&typed).filter(|v| *v >= 0.0);
                if number.is_some() || typed.trim().is_empty() {
                    people = number;
                }
            }
            SpaceField::Temperature => {
                let number = crate::element_props::number(&typed);
                if number.is_some() || typed.trim().is_empty() {
                    temperature = number;
                }
            }
        }
        if (&zone, people, temperature) != (&space.zone, space.people, space.temperature) {
            self.say_of_space(space, |room| (room.zone, room.people, room.temperature) = (zone, people, temperature));
            self.show_modelled();
            // the model shown was made again: the space is selected in it as it was
            self.select_space(k);
        }
        self.modeller.zone_typing = Some((k, field, typed));
    }

    /// Says what the space selected is for, by its key; an empty one takes it back.
    fn use_space_as(&mut self, usage: &str) {
        let Some(k) = self.selected_space() else { return };
        self.end_typing();
        let Some(space) = self.spaces().into_iter().nth(k).filter(|s| s.usage != usage) else { return };
        self.say_of_space(&space, |room| room.usage = usage.to_string());
        self.modeller.air_typing = None;
        self.show_modelled();
        self.select_space(k);
    }

    /// Says whether the space selected is heated.
    fn heat_space(&mut self, heated: bool) {
        let Some(k) = self.selected_space() else { return };
        self.end_typing();
        let Some(space) = self.spaces().into_iter().nth(k).filter(|s| s.unheated == heated) else { return };
        self.say_of_space(&space, |room| room.unheated = !heated);
        self.show_modelled();
        self.select_space(k);
    }

    /// The Definition section for the one space selected: its name, its zone, the people it is for
    /// and the air it needs, typed in.
    fn space_properties(&self, p: crate::theme::Palette, l: openaec_ui::Language) -> Option<iced::Element<'static, crate::app::Message>> {
        if !self.annotates { return None; }
        let k = self.selected_space()?;
        let space = self.spaces().into_iter().nth(k)?;
        let shown = match &self.modeller.space_typing {
            Some((of, typed)) if *of == k => typed.clone(),
            _ => space.name,
        };
        use crate::app::Message;
        let mut rows = iced::widget::Column::new().spacing(4).push(openaec_ui::design::widgets::text_row(p.look, l.text("Naam", "Name"), "", &shown, Message::SpaceName, Some(Message::SpaceNameDone)));
        let fields = [(SpaceField::Zone, l.text("Zone", "Zone"), space.zone), (SpaceField::People, l.text("Personen", "People"), space.people.map_or(String::new(), |v| v.to_string())), (SpaceField::Temperature, l.text("Temperatuur (°C)", "Temperature (°C)"), space.temperature.map_or(String::new(), |v| v.to_string()))];
        for (field, label, said) in fields {
            let shown = match &self.modeller.zone_typing {
                Some((of, typing, typed)) if (*of, *typing) == (k, field) => typed.clone(),
                _ => said,
            };
            rows = rows.push(openaec_ui::design::widgets::text_row(p.look, label, "", &shown, move |typed| Message::SpaceSaid(field, typed), Some(Message::SpaceSaidDone)));
        }
        rows = rows.push(openaec_ui::design::widgets::checkbox(p.look, l.text("Verwarmd", "Heated"), !space.unheated, Some(Message::SpaceHeated)));
        // what it is for, with the extension for the Netherlands
        if self.modeller.netherlands || !space.usage.is_empty() {
            let title = l.text("Gebruik (Bbl)", "Use (Bbl)");
            let names: Vec<&'static str> = std::iter::once(l.text("niet gezegd", "not said")).chain(RoomUse::ALL.map(|r| usage_name(r, l))).collect();
            let usage = RoomUse::of_key(&space.usage);
            let now = usage.and_then(|r| RoomUse::ALL.iter().position(|a| *a == r)).map_or(0, |i| i + 1);
            let (shown, all) = (names[now], names.clone());
            let picked = move |name: &'static str| Message::SpaceUsage(all.iter().position(|n| *n == name).and_then(|i| i.checked_sub(1)).map_or("", |i| RoomUse::ALL[i].key()));
            rows = rows.push(
                iced::widget::row![
                    iced::widget::text(title).size(12).color(p.text_muted).width(iced::Length::FillPortion(2)),
                    openaec_ui::design::a11y::menu::pick_list(names, Some(shown), picked).label(title).text_size(12).padding([2, 6]).width(iced::Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
            if usage.is_some_and(|u| u.per_person().is_some()) && space.people.is_none() {
                rows = rows.push(openaec_ui::design::widgets::note(p.look, l.text("De lucht hangt af van het aantal personen: vul dat in.", "The air goes by the number of people: fill it in.")));
            }
        }
        let ways = [(AirWay::In, l.text("Toevoer nodig (m³/h)", "Supply air needed (m³/h)"), space.needs.supply), (AirWay::Out, l.text("Afvoer nodig (m³/h)", "Extract air needed (m³/h)"), space.needs.extract)];
        for (way, label, said) in ways {
            let shown = match &self.modeller.air_typing {
                Some((of, typing, typed)) if (*of, *typing) == (k, way) => typed.clone(),
                _ => said.map_or(String::new(), |v| v.to_string()),
            };
            rows = rows.push(openaec_ui::design::widgets::text_row(p.look, label, "", &shown, move |typed| Message::SpaceAir(way, typed), Some(Message::SpaceAirDone)));
        }
        rows = rows.push(openaec_ui::design::widgets::button(p.look, l.text("Plinten leggen", "Lay skirting boards"), openaec_ui::design::widgets::ButtonKind::Secondary, openaec_ui::design::widgets::Density::Compact, None, Some(Message::Skirting)));
        Some(rows.into())
    }

    /// The name typed for the space selected: in use at once.
    fn type_space_name(&mut self, typed: String) {
        let Some(k) = self.selected_space() else { return };
        // (typed in the field of another space it is a step of its own)
        if self.modeller.space_typing.as_ref().is_none_or(|(of, _)| *of != k) {
            self.end_typing();
        }
        self.name_space(k, &typed);
        // the model shown was made again: the space is selected in it as it was
        self.select_space(k);
        self.modeller.space_typing = Some((k, typed));
    }

    /// What every plan says and draws by itself, made again from the model: the name and the
    /// area of each space of its level, and the swing of each door standing on it; a structural
    /// plan the labels of its beams and columns and the numbers of its piles instead (see
    /// `structure`). Called after every change of the model and when a plan is made.
    fn tag_plans_impl(&mut self) {
        use crate::drawing::{workshop as office, workshop_views as office_views, substructure};
        use crate::document::{Align, Note, NOTE_HEIGHT};
        let spaces = self.spaces();
        let grid = self.modeller.model.grid;
        // each door and window: its level, the middle of its foot, the way its width runs, its
        // width, how thick its leaf or pane is, and (a window) how high it stands and reaches
        let openings: Vec<(bim_core::ElementId, Option<String>, glam::DVec3, DVec2, glam::DVec3, bool, bool)> = self
            .modeller
            .model
            .iter()
            .filter(|e| matches!(&e.shape, Shape::Point(p) if p.opening.is_some()))
            .filter_map(|e| match e.shape_in_project(&grid) {
                Shape::Point(p) if matches!(p.opening, Some(bim_core::OpeningKind::Door | bim_core::OpeningKind::Window)) => Some((e.id, e.level.clone(), p.at, DVec2::from_angle(p.rotation), p.size, p.opening == Some(bim_core::OpeningKind::Door), p.mirrored)),
                _ => None,
            })
            .collect();
        let levels: Vec<(String, f64)> = self.document.levels().iter().map(|l| (l.path.clone(), l.elevation)).collect();
        // the schedules put together in the project, as texts: a column of figures stands right
        self.work_out_own_schedules();
        let own: Vec<(String, String, Vec<Vec<String>>, Vec<usize>)> = (self.document.plans().iter())
            .filter_map(|p| {
                let table = self.own_table_of(&p.path)?;
                let said = |r: &crate::model::ScheduleRow| r.cells.iter().map(|c| c.clone().unwrap_or_default()).collect::<Vec<_>>();
                let figures = (0..table.columns.len()).filter(|&c| {
                    let mut said = table.rows.iter().filter(|r| !r.total).filter_map(|r| r.cells.get(c)?.as_deref()).filter(|t| !t.is_empty()).peekable();
                    said.peek().is_some() && said.all(|t| crate::document::own_schedule::number(t).is_some())
                });
                Some((p.path.clone(), table.title.clone(), std::iter::once(table.columns.clone()).chain(table.rows.iter().map(said)).collect(), figures.collect()))
            })
            .collect();
        let model = &self.modeller.model;
        let source = self.models.iter().position(|m| Some(m.model.id) == self.modeller.shown && m.visible).map(|i| i as u32);
        // what a view leaves out by the phase it stands in, or by its type, has no label or symbol
        // on it either
        let of_types = |path: &str| -> Vec<bim_core::ElementId> {
            let Some(scene) = self.model.as_deref() else { return Vec::new() };
            self.types_out(path).into_iter().map(|id| scene.element_key(id)).filter(|key| Some(key.model) == source).map(|key| bim_core::ElementId(key.source)).collect()
        };
        let out: std::collections::HashMap<String, std::collections::HashSet<bim_core::ElementId>> = (self.document.plans().iter())
            .map(|p| (p.path.clone(), self.phased_elements(&p.path).into_iter().filter(|(_, look)| *look == crate::document::phases::PhaseLook::Hidden).map(|(id, _)| id).chain(of_types(&p.path)).collect::<std::collections::HashSet<_>>()))
            .filter(|(_, ids)| !ids.is_empty())
            .collect();
        // and a member that has a label of its own is named by that alone
        let labelled: std::collections::HashMap<String, std::collections::HashSet<bim_core::ElementId>> = self.document.plans().iter()
            .map(|p| (p.path.clone(), self.members_labelled(&p.path))).filter(|(_, ids)| !ids.is_empty()).collect();
        let top_word = if self.modeller.top_word.is_empty() { "top" } else { self.modeller.top_word };
        let office_style = self.house.key.eq_ignore_ascii_case("3bm");
        let pile_types: Vec<_> = self.document.plans().iter().filter(|p| super::structure::is_pile_legend(p))
            .flat_map(|p| {
                let legend = &p.presentation["legend"];
                let imported = (p.drawing.as_deref() != Some("pile-schedule")).then_some(&legend["rows"]);
                let rows = imported.into_iter().filter_map(|v| v.as_array()).flatten().filter_map(|row| row["type"].as_str());
                rows.chain(legend["typeAliases"].as_array().into_iter().flatten().filter_map(|v| v.as_str()))
            }).map(str::to_owned).collect();
        let registered: Vec<_> = self.document.plans().iter().filter(|p| p.drawing.as_deref() != Some("pile-schedule") && super::structure::is_pile_legend(p))
            .flat_map(|p| p.presentation["legend"]["elementIds"].as_array().into_iter().flatten())
            .filter_map(|id| id.as_u64().map(bim_core::ElementId)).collect();
        let library = &self.library;
        let kept = &self.modeller.kept.shown;
        let imported = self.model.as_deref().filter(|_| self.document.plans().iter().any(|p| p.kind.structural()))
            .map(super::pile_symbols::from_scene).unwrap_or_default();
        // the objects a floor plan draws by a 2D component, and between what heights each plan shows
        let pictured = super::plan_components::laid(model, library);
        let ranges: std::collections::HashMap<String, (f64, f64)> = (self.document.plans().iter().filter(|_| !pictured.is_empty()))
            .filter_map(|p| Some((p.path.clone(), (self.document.plan_range(p)?.0, self.document.plan_range(p)?.1.max(self.document.services_top(p)?))))).collect();
        // and at what level of detail each shows them
        let classes: std::collections::BTreeSet<&'static str> = pictured.iter().map(|o| o.class).collect();
        let levels_of: std::collections::HashMap<(String, &'static str), bim_library::detail::Detail> = ranges.keys()
            .flat_map(|path| classes.iter().map(move |class| (path, *class))).map(|(path, class)| ((path.clone(), class), self.class_level(path, class))).collect();
        // of what is made in a phase no more than that says
        let by_phase: std::collections::HashMap<(String, bim_core::ElementId), bim_library::detail::Detail> = (ranges.keys().filter(|_| self.document.phases_say_detail()))
            .flat_map(|path| pictured.iter().map(move |o| (path, o)))
            .filter_map(|(path, o)| Some(((path.clone(), o.id), self.most_by_phase(path, o.class, &model.get(o.id)?.phase)?.level()))).collect();
        let bar_words = self.bar_words();
        let plank_words = self.plank_words();
        let zero = self.document.reference_height();
        let standard = &self.standard;
        // what the elements are that have a table of it on their drawing
        let l = crate::app::widgets::standalone_language();
        let said: std::collections::HashMap<_, _> = self.document.plans().iter().map(|p| &p.presentation["schedule"]).filter(|s| s["of"] == "element")
            .filter_map(|s| s["element"].as_u64().map(bim_core::ElementId)).map(|id| (id, self.element_rows(id, l))).collect();
        let said = |id| said.get(&id).cloned().unwrap_or_default();
        // the schedules that stand on a sheet as a table
        let listed: std::collections::HashMap<String, crate::model::Schedule> = self.document.plans().iter()
            .filter_map(|p| Some((p.path.clone(), self.schedule_shown(&p.presentation["schedule"])?.clone()))).collect();
        // the workshop's drawings of an element, made once for all the views that show one
        let lang = crate::app::kinds::library::explorer_tab::lang(crate::app::widgets::standalone_language());
        let workshop: std::cell::RefCell<std::collections::HashMap<u64, Vec<crate::drawing2d::Drawing2d>>> = Default::default();
        let named = |key: &str| library.material(key).map_or_else(|| key.to_string(), |m| m.name(lang).to_string());
        // the framed systems, when a view shows them in the office's layout
        let of_office = |p: &serde_json::Value| p["workshop"].is_object() || matches!(p["schedule"]["of"].as_str(), Some("timber" | "sheets" | "base" | "totals" | "cover")) || p["schedule"]["part"].as_str().is_some_and(|part| office::PARTS.contains(&part));
        let wanted = self.document.plans().iter().any(|p| of_office(&p.presentation)) || self.document.sections().iter().any(|s| of_office(&s.presentation));
        let (framed, plain) = if wanted { (office::Framed::all(model), office_views::Plain::all(model)) } else { Default::default() };
        let base = if wanted { substructure::Base::of(model) } else { None };
        let ties = base.as_ref().map(|b| b.ties.as_slice()).unwrap_or_default();
        let project = self.document.sheets().first().map(|s| self.document.title_value(s, bim_library::house::Field::Project).to_string()).unwrap_or_default();
        let about = office::About {
            project: project.clone(),
            number: self.document.sheets().first().map(|s| self.document.title_value(s, bim_library::house::Field::ProjectNumber).to_string()).unwrap_or_default(),
            address: library.template_known(bim_library::template::UNIT_SHEET).and_then(|t| Some(t.sheet.as_ref()?.address.clone())).unwrap_or_default(),
        };
        let ui = crate::app::widgets::standalone_language();
        let say = |nl: &'static str, en: &'static str| ui.text(nl, en);
        let height = |plan: &crate::document::PlanView| levels.iter().find(|(path, _)| *path == plan.level).map_or(0.0, |(_, e)| *e) + plan.cut;
        let details: Vec<office_views::Callout> = if wanted {
            self.document.sections().iter().filter_map(office_views::Callout::of_section).chain(self.document.plans().iter().filter_map(|p| office_views::Callout::of_plan(p, height(p)))).collect()
        } else {
            Vec::new()
        };
        let sheets: Vec<[String; 4]> = if wanted {
            use bim_library::house::Field;
            self.document.sheets().iter().map(|s| [Field::Number, Field::Title, Field::Date, Field::Status].map(|f| self.document.title_value(s, f).to_string())).collect()
        } else {
            Vec::new()
        };
        // a structural section says its floors, columns and beams
        let structural = |s: &crate::document::SectionView| {
            use super::structure::section_tags::{DETAIL, KIND};
            s.is_upright() && s.drawing.as_deref().is_some_and(|kind| [KIND, DETAIL].contains(&kind) && standard.kind(kind).is_some())
        };
        // the heights of the levels it shows, at the left of their lines: their names stand right
        let heights = (zero, self.document.level_basis());
        let levels_at: std::collections::HashMap<String, Vec<([f64; 2], String)>> = self.document.sections().iter().filter(|s| structural(s)).map(|s| {
            let left = self.view_datums(&s.path).into_iter().filter_map(|d| Some((if d.a[0] <= d.b[0] { d.a } else { d.b }, bim_core::nap::level_label(d.level?, heights.0, heights.1)))).collect();
            (s.path.clone(), left)
        }).collect();
        let elevations: Vec<f64> = self.document.levels().iter().map(|l| l.elevation).collect();
        self.document.set_section_marks(|s| {
            if structural(s) {
                let mut tags = super::structure::section_tags::section_tags(model, s, &elevations, |e| s.layers.get(e.class()) != Some(&false) && !source.is_some_and(|model| {
                    s.hidden.contains(&crate::units::UnitKey::Element(crate::model::ElementKey { model, source: e.id.0 }))
                }), |id| library.system_name(id, lang));
                let paper = s.scale * NOTE_HEIGHT;
                tags.extend(levels_at.get(&s.path).into_iter().flatten().map(|(at, text)| Note {
                    at: [at[0] - 0.6 * paper, at[1] - paper / 2.0], text: text.clone(), size: NOTE_HEIGHT, align: Align::Right, angle: 0.0, face: crate::typeface::Face::default(), level: false, ty: None, rule: None,
                }));
                return crate::document::OwnMarks { tags, ..Default::default() };
            }
            let Some(asked) = office_views::Asked::read(&s.presentation) else { return Default::default() };
            let made = office_views::annotate(&framed, &plain, ties, &office_views::Lens::section(s), s.scale, s.crop, &asked, &details, &say, &named);
            crate::document::OwnMarks { tags: made.notes, symbols: made.lines, pens: made.pens, fills: made.fills, tag_targets: Vec::new() }
        });
        let rules = self.document.bar_rules();
        // (counted for the first table that asks, once for them all)
        let (counted, shown_before) = (std::cell::OnceCell::new(), &self.modeller.kept);
        let bars = || counted.get_or_init(|| super::structure::tables::kept_bar_rows(model, shown_before, &rules, &bar_words)).as_slice();
        self.document.set_plan_tags(|plan| {
            if let Some(table) = own.iter().find(|t| t.0 == plan.path) {
                return super::structure::tables::table_drawing(plan, &table.1, &table.2, &table.3);
            }
            let made = if let Some(asked) = office_views::Asked::read(&plan.presentation) {
                Some(office_views::annotate(&framed, &plain, ties, &office_views::Lens::plan(height(plan)), plan.scale, plan.crop, &asked, &details, &say, &named))
            } else {
                let of = &plan.presentation["schedule"];
                match of["of"].as_str() {
                    Some("timber") => Some(office::quantities(&framed, &say, &named)),
                    Some("sheets") => Some(office::sheet_list(&sheets, &say)),
                    Some("base") => base.as_ref().and_then(|b| substructure::part(b, of["part"].as_str()?, &say)),
                    Some("totals") => Some(substructure::totals(base.as_ref(), &framed, &say, &named)),
                    Some("cover") => Some(substructure::cover(&project, &sheets, &say)),
                    Some("element") => (|| {
                        let f = framed.iter().find(|f| Some(f.id.0) == of["element"].as_u64())?;
                        office::part(f, &framed, (of["unit"].as_u64()? as usize).checked_sub(1)?, of["part"].as_str()?, plan.scale, &about, &say, &named)
                    })(),
                    _ => None,
                }
            };
            if let Some(made) = made {
                plan.crop = Some((made.lo, made.hi));
                plan.symbol_pens = made.pens;
                plan.symbol_fills = made.fills;
                return (made.notes, made.lines);
            }
            if let Some(table) = super::structure::tables::assembly_table(model, &bars, &rules, plan, &bar_words, &said, |level| super::structure::plank_table(kept, model, library, level, &plank_words), listed.get(&plan.path), zero) {
                return table;
            }
            if plan.presentation["schedule"]["of"] == "element" {
                let of = &plan.presentation["schedule"];
                let (Some(id), Some(part)) = (of["element"].as_u64(), of["part"].as_str()) else { return Default::default() };
                let Some(element) = model.get(bim_core::ElementId(id)) else { return Default::default() };
                let mut made = workshop.borrow_mut();
                let drawings = made.entry(id).or_insert_with(|| crate::element_drawing::element_drawings(model, element, &named));
                let Some(drawing) = drawings.iter().find(|d| crate::element_drawing::part_of(d, element) == part) else { return Default::default() };
                let marks = crate::element_drawing::marks(drawing, element);
                plan.crop = Some((marks.lo, marks.hi));
                plan.symbol_pens = marks.pens;
                return (marks.notes, marks.lines);
            }
            if office_style && !registered.is_empty() && !plan.marks_piles() && plan.kind.looks_up() && plan.drawing.as_deref() == Some("pile-plan") {
                super::pile_symbols::adopt_registered_symbols(model, &registered, plan);
            }
            if super::structure::is_pile_legend(plan) {
                return super::structure::schedule_table(model, library, plan, &self.house, &pile_types);
            }
            let out = out.get(&plan.path);
            // (by what the plan has switched off, taken along: what is drawn on it is written on it)
            let (layers, hidden) = (plan.layers.clone(), plan.hidden.clone());
            let shown = |id: bim_core::ElementId, class: &str| {
                !out.is_some_and(|out| out.contains(&id)) && layers.get(class) != Some(&false) && !source.is_some_and(|model| {
                    hidden.contains(&crate::units::UnitKey::Element(crate::model::ElementKey { model, source: id.0 }))
                })
            };
            if plan.kind.structural() {
                let elevation = levels.iter().find(|(path, _)| *path == plan.level).map_or(0.0, |(_, e)| *e);
                let visible = |e: &bim_core::Element| shown(e.id, e.class());
                // An authored drawing already has its own annotation layout, including
                // which members were left unlabelled. Keep explicit drawing-set labels.
                let authored = plan.presentation.get("origin").is_some() || !plan.lines.is_empty() || !plan.notes.is_empty();
                // a plan of the piles names what lies on them, not the columns that stand on that:
                // those would be written over the numbers
                let column = |e: &bim_core::Element| plan.kind.looks_up() && !authored && matches!(&e.shape, bim_core::Shape::Linear(l)
                    if e.linear_kind() == Some(bim_core::LinearKind::Column) && l.start.distance(l.end) > l.profile.profile().map_or(0.0, |p| {
                        let (lo, hi) = p.outer().iter().fold((glam::DVec2::INFINITY, glam::DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
                        (hi - lo).max_element()
                    }));
                // (or nothing but the piles, when the plan says so)
                let piles_only = plan.kind.looks_up() && plan.presentation["member_names"] == "piles";
                let left_out = |e: &bim_core::Element| column(e) || (piles_only && e.linear_kind() != Some(bim_core::LinearKind::Pile));
                let unnamed: std::collections::BTreeSet<_> = model.iter().filter(|e| left_out(e)).map(|e| e.id).collect();
                let labelled = labelled.get(&plan.path);
                let mut bindings = Vec::new();
                // its floors by their planks, or by the way each field spans
                let spans = plan.kind == crate::document::PlanKind::Structural && plan.presentation["floor_names"] == "span";
                let sizes_only = plan.kind == crate::document::PlanKind::Structural && plan.presentation["member_names"] == "size";
                let (mut tags, leaders) = super::structure::member_tags(model, |e| if spans { Vec::new() } else { super::structure::kept_planks(kept, model, library, e) }, &plan.level, [elevation, super::structure::lowest(levels.iter().map(|(_, e)| *e))], plan.scale, top_word, !plan.marks_piles(), sizes_only.then_some(elevation + plan.cut),
                    |e| visible(e) && !unnamed.contains(&e.id) && !labelled.is_some_and(|ids| ids.contains(&e.id)) && !(e.source.is_some() && (authored || e.level.is_none())) ,
                    |k, id| bindings.push((k, format!("member.{}", id.0))));
                let mut span_lines = Vec::new();
                let lang = if top_word == "b.k." { bim_library::Lang::Nl } else { bim_library::Lang::En };
                if plan.kind == crate::document::PlanKind::Structural && plan.presentation["wall_names"] == "size" {
                    let before = tags.len();
                    tags.extend(super::structure::wall_names(model, &plan.level, elevation + plan.cut, plan.scale, if lang == bim_library::Lang::Nl { "Wand" } else { "Wall" },
                        |id| library.name(id, lang), visible, |k, id| bindings.push((before + k, format!("wall.{}", id.0)))));
                }
                if spans {
                    let before = tags.len();
                    let (notes, lines) = super::structure::floor_spans(model, library, &plan.level, plan.scale, top_word,
                        |id| library.system_name(id, lang).unwrap_or_else(|| id.to_string()), visible,
                        |k, id| bindings.push((before + k, format!("floor.{}", id.0))));
                    tags.extend(notes);
                    span_lines = lines;
                }
                // what is written the same said once to an area, when the plan says so (metres on
                // paper: the name of a floor or a wall serves further round than the size of a column or a beam)
                let mut leaders = leaders;
                if plan.kind == crate::document::PlanKind::Structural && plan.presentation["label_repeat"] == "once" {
                    let mut room = vec![None; tags.len()];
                    for (k, key) in &bindings {
                        let column = leaders.iter().any(|(at, _)| at == k);
                        room[*k] = Some(plan.scale * if key.starts_with("floor.") || key.starts_with("wall.") { 0.25 } else if column { 0.15 } else { 0.1 });
                    }
                    let stays = super::structure::said_once(&tags, &room);
                    // (each of those that stay has another place among them)
                    let place = |k: usize| stays[..k].iter().filter(|s| **s).count();
                    bindings.retain(|(k, _)| stays[*k]);
                    bindings.iter_mut().for_each(|(k, _)| *k = place(*k));
                    leaders.retain(|(k, _)| stays[*k]);
                    leaders.iter_mut().for_each(|(k, _)| *k = place(*k));
                    let mut each = stays.iter();
                    tags.retain(|_| each.next() == Some(&true));
                }
                let mut held = vec![false; tags.len()];
                for (k,key) in bindings {
                    let stood = tags[k].at;
                    super::pile_symbols::bind_offset(plan, &mut tags[k], k, key);
                    held[k] = tags[k].at != stood;
                }
                if plan.kind == crate::document::PlanKind::Structural {
                    super::structure::stand_free(&mut tags, &held, plan.scale);
                }
                // (from where the texts stand now that those dragged are where they were put)
                span_lines.extend(leaders.into_iter().filter_map(|(k, to)| Some([to.to_array(), tags.get(k)?.at])));
                super::pile_symbols::member_labels(plan,model,source,&mut tags);
                let mut symbols = span_lines;
                if let Some(source) = source.filter(|_| plan.marks_piles() && plan.layers.get("IfcPile") != Some(&false)) {
                    super::pile_symbols::draw(model, library, plan, elevation, levels.iter().map(|(_, e)| *e).filter(|e| *e < elevation - 1e-6).fold(f64::NEG_INFINITY, f64::max), source, office_style, &|id| out.is_some_and(|out| out.contains(&id)), &mut tags, &mut symbols);
                    if let Some(scene) = self.model.as_deref() {
                        plan.symbol_hits.retain_mut(|hit| {
                            let key = crate::model::ElementKey { model: source, source: hit.element };
                            let Some(shown) = scene.element_with_key(key) else { return false };
                            hit.element = shown;
                            true
                        });
                    }
                }
                if let Some(scene) = self.model.as_deref() {
                    super::pile_symbols::project_symbols(plan, &imported, scene, &mut tags, &mut symbols);
                }
                return (tags, symbols);
            }
            let own_level = plan.level.clone();
            let on = |level: &Option<String>| level.as_deref().is_none_or(|l| l == own_level);
            let line = plan.scale * NOTE_HEIGHT * 1.6;
            let mut notes = Vec::new();
            // (a plan with the spaces off says no names of them either)
            let named = plan.layers.get("IfcSpace") != Some(&false);
            let here: Vec<&Space> = spaces.iter().filter(|s| s.on(&own_level)).collect();
            for (s, key) in here.iter().zip(tag_keys(&here)).filter(|_| named) {
                // (one with a label of its own here says itself by that)
                if plan.labels.iter().any(|l| l.room.is_some_and(|at| inside(&s.outline, at))) {
                    continue;
                }
                let middle = s.middle();
                let note = |text: String, down: f64| Note { at: [middle.x, middle.y - down], text, size: NOTE_HEIGHT, align: Align::Center, angle: 0.0, face: crate::typeface::Face::default(), level: false, ty: None, rule: None };
                // (dragged on this plan: the two keep together)
                for mut said in [note(s.name.clone(), 0.0), note(format!("{:.2} m²", s.area), line)] {
                    super::pile_symbols::bind_offset(plan, &mut said, notes.len(), key.clone());
                    notes.push(said);
                }
            }
            let mut lines = Vec::new();
            let elevation = levels.iter().find(|(path, _)| *path == plan.level).map_or(0.0, |(_, e)| *e);
            // (one that is not on the plan has no symbol there, nor one the plan draws as it stands)
            let by_symbol = ["IfcWindow", "IfcDoor"].map(|class| crate::drawing::view_look::Drawn::of(&plan.presentation, class) != Some(crate::drawing::view_look::Drawn::Geometry));
            for (_, _, at, along, size, door, mirrored) in openings.iter().filter(|d| on(&d.1) && by_symbol[usize::from(d.5)] && shown(d.0, if d.5 { "IfcDoor" } else { "IfcWindow" })) {
                // between its jambs; one too small for a frame is a block, cut as it stands
                let frame = bim_core::element::FRAME_WIDTH;
                if size.x <= 3.0 * frame || size.z <= 3.0 * frame {
                    continue;
                }
                let (middle, width) = (at.truncate(), size.x - 2.0 * frame);
                if !*door {
                    // a window the plan cuts: its pane, a line from jamb to jamb
                    let (sill, head) = (at.z - elevation, at.z + size.z - elevation);
                    if sill < plan.cut && head > plan.cut {
                        lines.push([(middle - *along * (width / 2.0)).to_array(), (middle + *along * (width / 2.0)).to_array()]);
                    }
                    continue;
                }
                lines.extend(door_swing(middle, *along, width, size.y, *mirrored));
            }
            // what a 2D component stands for
            if let Some(range) = ranges.get(&plan.path) {
                let level = |class| levels_of.get(&(plan.path.clone(), class)).copied().unwrap_or_default();
                lines.extend(pictured.iter().filter(|o| o.on(*range, &plan.presentation) && shown(o.id, o.class)).flat_map(|o| {
                    let most = by_phase.get(&(plan.path.clone(), o.id)).copied();
                    o.lines(most.map_or(level(o.class), |most| most.min(level(o.class)))).iter().copied()
                }));
            }
            // the wires between what is on a circuit, on a plan of the services
            if plan.drawing.as_deref() == Some(crate::document::SERVICES_PLAN) && layers.get(super::circuits::WIRES) != Some(&false) {
                let there = |e: &bim_core::Element| on(&e.level) && shown(e.id, e.class());
                for (key, text, at, drawn) in super::circuits::wires(model, plan.scale, there) {
                    let mut said = Note { at: at.to_array(), text, size: NOTE_HEIGHT, align: Align::Left, angle: 0.0, face: crate::typeface::Face::default(), level: false, ty: None, rule: None };
                    super::pile_symbols::bind_offset(plan, &mut said, notes.len(), key);
                    notes.push(said);
                    lines.extend(drawn);
                }
            }
            (notes, lines)
        });
        // what the labels say, of the model as it is
        if self.apply_followed_drawing_sets() {
            // (a room or a member labelled now is said by that alone; the next time round nothing changes)
            return self.tag_plans_impl();
        }
        self.tag_plan_labels();
    }

    /// The labels of the spaces over the viewport: each in the middle of its space. Not over a
    /// floor plan's tab, which says them itself, nor over a section or an elevation.
    fn space_labels(&self, ink: Color) -> Option<SpaceLabels> {
        if !self.modeller.in_modeller || self.modeller.shown.is_none() || self.modeller.sketch.is_some() || self.shown_view().is_some() {
            return None;
        }
        // only where the floors are looked down on: from the side the labels would lie over walls
        // and roofs
        if self.camera.pitch.abs() < LOOKING_DOWN {
            return None;
        }
        // of the level worked on: those of every storey lie over each other from above
        let (_, _, level) = self.work_plane();
        let labels: Vec<(Vec3, String)> = self
            .spaces()
            .into_iter()
            .filter(|s| s.level.is_none() || s.level == level)
            .map(|s| {
                (s.middle().extend(s.z).as_vec3(), format!("{}\n{:.2} m²", s.name, s.area))
            })
            .collect();
        (!labels.is_empty()).then(|| SpaceLabels { labels, view_proj: self.camera.view_proj(self.aspect()) * self.model_matrix(), ink })
    }
}

/// The spaces' names and areas drawn over the viewport.
pub struct SpaceLabels {
    pub labels: Vec<(Vec3, String)>,
    /// Model to clip space.
    pub view_proj: Mat4,
    pub ink: Color,
}

impl<M> canvas::Program<M> for SpaceLabels {
    type State = ();

    fn draw(&self, _state: &(), renderer: &iced::Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("SpaceLabels");
        let mut frame = Frame::new(renderer, bounds.size());
        for (at, text) in &self.labels {
            let c = self.view_proj.project_point3(*at);
            if !(0.0..=1.0).contains(&c.z) {
                continue;
            }
            frame.fill_text(canvas::Text {
                content: text.clone(),
                position: Point::new((c.x + 1.0) / 2.0 * bounds.width, (1.0 - c.y) / 2.0 * bounds.height),
                color: self.ink,
                size: 12.0.into(),
                align_x: iced::widget::text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

/// What a plan draws of a door `width` wide between its jambs, its middle at `middle` and its
/// width running `along`: hinged at the jamb at the start of its width (at its end when it is
/// hung the other way, `mirrored`), its leaf open square to the wall on the left of the way its
/// width runs (as thick as it is), and the quarter circle its end runs to the other jamb.
pub(crate) fn door_swing(middle: DVec2, along: DVec2, width: f64, thickness: f64, mirrored: bool) -> Vec<[[f64; 2]; 2]> {
    let hand = if mirrored { -1.0 } else { 1.0 };
    let hinge = middle - along * (hand * width / 2.0);
    let leaf = |turn: f64| hinge + DVec2::from_angle(hand * turn).rotate(along * hand) * width;
    let thick = along * (hand * thickness.clamp(0.02, 0.06));
    let tip = leaf(std::f64::consts::FRAC_PI_2);
    let mut lines = vec![[hinge.to_array(), tip.to_array()], [tip.to_array(), (tip + thick).to_array()], [(tip + thick).to_array(), (hinge + thick).to_array()]];
    const STEPS: usize = 12;
    let turn = |k: usize| std::f64::consts::FRAC_PI_2 * k as f64 / STEPS as f64;
    lines.extend((0..STEPS).map(|k| [leaf(turn(k)).to_array(), leaf(turn(k + 1)).to_array()]));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(a: (f64, f64), b: (f64, f64)) -> Bound {
        Bound { a: DVec2::new(a.0, a.1), b: DVec2::new(b.0, b.1), half: 0.1, reach: 0.1 }
    }

    fn areas(bounds: &[Bound]) -> Vec<f64> {
        let mut areas: Vec<f64> = regions(bounds).iter().map(|r| (signed_area(r) * 1e6).round() / 1e6).collect();
        areas.sort_by(f64::total_cmp);
        areas
    }

    #[test]
    fn a_cavity_is_no_space_and_a_thin_wall_going_on_as_a_thick_one_steps_the_outline() {
        let leaf = |x0: f64, y0: f64, x1: f64, y1: f64, half: f64| {
            [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))].map(|(a, b)| Bound { a: DVec2::new(a.0, a.1), b: DVec2::new(b.0, b.1), half, reach: half })
        };
        // an outer leaf round an inner leaf, a cavity of 5 cm between them: one room, not a
        // second one around it
        let mut house: Vec<Bound> = leaf(0.0, 0.0, 6.0, 4.0, 0.05).into();
        house.extend(leaf(0.2, 0.2, 5.8, 3.8, 0.1));
        assert_eq!(areas(&house), vec![5.4 * 3.4]);
        // and with a tie across the cavity, which makes a closed strip of it
        house.push(Bound { a: DVec2::new(0.0, 2.0), b: DVec2::new(0.2, 2.0), half: 0.05, reach: 0.05 });
        house.push(Bound { a: DVec2::new(6.0, 2.0), b: DVec2::new(5.8, 2.0), half: 0.05, reach: 0.05 });
        assert_eq!(areas(&house), vec![5.4 * 3.4]);
        // a side of two walls in one line, 100 and 300 thick: the outline steps, it does not
        // shoot away to where the two faces would cross
        let mut room = vec![wall((6.0, 0.0), (6.0, 4.0)), wall((6.0, 4.0), (0.0, 4.0)), wall((0.0, 4.0), (0.0, 0.0))];
        room.push(Bound { a: DVec2::new(0.0, 0.0), b: DVec2::new(3.0, 0.0), half: 0.05, reach: 0.05 });
        room.push(Bound { a: DVec2::new(3.0, 0.0), b: DVec2::new(6.0, 0.0), half: 0.15, reach: 0.15 });
        let found = regions(&room);
        assert_eq!(found.len(), 1);
        assert!(found[0].iter().all(|p| p.x > 0.0 && p.x < 6.0 && p.y > 0.0 && p.y < 4.0), "{:?}", found[0]);
        assert!((signed_area(&found[0]) - (5.8 * 3.9 - 2.9 * 0.05 - 2.9 * 0.15)).abs() < 1e-9, "{}", signed_area(&found[0]));
    }

    #[test]
    fn four_walls_close_in_one_space_between_their_inner_faces() {
        let room = [wall((0.0, 0.0), (6.0, 0.0)), wall((6.0, 0.0), (6.0, 4.0)), wall((6.0, 4.0), (0.0, 4.0)), wall((0.0, 4.0), (0.0, 0.0))];
        assert_eq!(areas(&room), vec![5.8 * 3.8]);
        // three walls close nothing in; a fourth that stops short does not either
        assert!(regions(&room[..3]).is_empty());
        let open = [room[0], room[1], room[2], wall((0.0, 4.0), (0.0, 1.0))];
        assert!(regions(&open).is_empty());
    }

    #[test]
    fn a_wall_between_two_others_makes_two_spaces_and_a_loose_wall_none() {
        // a partition from the south wall's inner face to the north wall's: it ends on their faces
        let house = [
            wall((0.0, 0.0), (6.0, 0.0)),
            wall((6.0, 0.0), (6.0, 4.0)),
            wall((6.0, 4.0), (0.0, 4.0)),
            wall((0.0, 4.0), (0.0, 0.0)),
            wall((2.0, 0.1), (2.0, 3.9)),
            // a wall standing loose in the larger room
            wall((3.5, 1.0), (5.0, 1.0)),
        ];
        assert_eq!(areas(&house), vec![1.8 * 3.8, 3.8 * 3.8]);
        // two walls that cross make four spaces of one
        let crossed = [house[0], house[1], house[2], house[3], wall((3.0, 0.0), (3.0, 4.0)), wall((0.0, 2.0), (6.0, 2.0))];
        assert_eq!(areas(&crossed), vec![2.8 * 1.8; 4]);
    }

    /// The regions as they are defined: every wall laid beside every other. What the search by
    /// place finds must be this.
    fn plainly(bounds: &[Bound]) -> Vec<Vec<DVec2>> {
        // where each axis is cut: its own ends, where another ends on it, and where another crosses it
        let mut ends: Vec<(DVec2, DVec2)> = bounds.iter().map(|w| (w.a, w.b)).collect();
        let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; bounds.len()];
        for i in 0..bounds.len() {
            for j in 0..bounds.len() {
                if i == j {
                    continue;
                }
                let (c, d) = (bounds[j].a, bounds[j].b);
                let r = d - c;
                let length = r.length();
                if length < SAME {
                    continue;
                }
                // an end of wall i that lies on wall j, between its ends: it ends there
                for end in 0..2 {
                    let p = if end == 0 { ends[i].0 } else { ends[i].1 };
                    let t = (p - c).dot(r) / (length * length);
                    let foot = c + r * t;
                    if t * length > SAME && (1.0 - t) * length > SAME && foot.distance(p) <= bounds[j].reach + REACH {
                        if end == 0 {
                            ends[i].0 = foot;
                        } else {
                            ends[i].1 = foot;
                        }
                        cuts[j].push(t);
                    }
                }
            }
        }
        for i in 0..bounds.len() {
            for j in i + 1..bounds.len() {
                let ((a, b), (c, d)) = (ends[i], ends[j]);
                let (r, s) = (b - a, d - c);
                let denom = r.perp_dot(s);
                if denom.abs() < 1e-9 * r.length() * s.length() {
                    continue;
                }
                let (t, u) = ((c - a).perp_dot(s) / denom, (c - a).perp_dot(r) / denom);
                if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 {
                    cuts[i].push(t);
                    cuts[j].push(u);
                }
            }
        }
        // the points, each once, and the stretches between them with their wall's half thickness
        let mut points: Vec<DVec2> = Vec::new();
        let mut node = |p: DVec2| match points.iter().position(|q| q.distance(p) <= SAME * 10.0) {
            Some(k) => k,
            None => {
                points.push(p);
                points.len() - 1
            }
        };
        let mut edges: Vec<(usize, usize, f64)> = Vec::new();
        for (i, cut) in cuts.iter_mut().enumerate() {
            cut.sort_by(f64::total_cmp);
            let (a, b) = ends[i];
            let along: Vec<usize> = cut.iter().map(|t| node(a + (b - a) * *t)).collect();
            for pair in along.windows(2) {
                if pair[0] != pair[1] && !edges.iter().any(|e| (e.0, e.1) == (pair[0], pair[1]) || (e.0, e.1) == (pair[1], pair[0])) {
                    edges.push((pair[0], pair[1], bounds[i].half));
                }
            }
        }
        // what ends loose closes nothing in
        // (how many stretches meet at each point is kept, not counted again for every stretch: a
        // storey of some hundreds of walls is searched in a moment)
        let mut degree = vec![0usize; points.len()];
        for e in &edges {
            degree[e.0] += 1;
            degree[e.1] += 1;
        }
        let mut kept = vec![true; edges.len()];
        loop {
            let mut gone = false;
            for (k, e) in edges.iter().enumerate() {
                if kept[k] && (degree[e.0] < 2 || degree[e.1] < 2) {
                    kept[k] = false;
                    degree[e.0] -= 1;
                    degree[e.1] -= 1;
                    gone = true;
                }
            }
            if !gone {
                break;
            }
        }
        let mut kept = kept.into_iter();
        edges.retain(|_| kept.next().unwrap_or(true));
        // each stretch walked both ways; at its head the walk turns to the next stretch clockwise, so
        // a region is walked with its inside on the left
        let halves: Vec<(usize, usize, f64)> = edges.iter().flat_map(|e| [(e.0, e.1, e.2), (e.1, e.0, e.2)]).collect();
        let angle = |h: &(usize, usize, f64)| {
            let d = points[h.1] - points[h.0];
            d.y.atan2(d.x)
        };
        let next = |h: usize| -> usize {
            let (from, at, _) = halves[h];
            let back = angle(&(at, from, 0.0));
            // the outgoing stretch at the smallest turn clockwise from the way back
            (0..halves.len())
                .filter(|k| halves[*k].0 == at && halves[*k].1 != from)
                .min_by(|x, y| {
                    let turn = |k: usize| (back - angle(&halves[k])).rem_euclid(std::f64::consts::TAU);
                    turn(*x).total_cmp(&turn(*y))
                })
                .unwrap_or(h ^ 1)
        };
        let mut walked = vec![false; halves.len()];
        // each region found: the ring of its walls' axes and the outline between their inner faces
        let mut found: Vec<(Vec<DVec2>, Vec<DVec2>)> = Vec::new();
        for start in 0..halves.len() {
            if walked[start] {
                continue;
            }
            let (mut ring, mut thick, mut h) = (Vec::new(), Vec::new(), start);
            while !walked[h] {
                walked[h] = true;
                ring.push(points[halves[h].0]);
                thick.push(halves[h].2);
                h = next(h);
            }
            if h != start || ring.len() < 3 || signed_area(&ring) <= SAME {
                continue;
            }
            // each side half its wall's thickness in: the corners where the inner faces meet
            let n = ring.len();
            let side = |k: usize| {
                let (a, b) = (ring[k], ring[(k + 1) % n]);
                let inward = (b - a).normalize_or_zero().perp() * thick[k];
                (a + inward, b + inward)
            };
            // where two sides run on in one line (a thin wall going on as a thick one) their inner
            // faces do not cross: the outline steps from the one face to the other there
            let inner: Vec<DVec2> = (0..n)
                .flat_map(|k| {
                    let ((a, b), (c, d)) = (side((k + n - 1) % n), side(k));
                    let (r, s) = ((b - a).normalize_or_zero(), (d - c).normalize_or_zero());
                    if r.perp_dot(s).abs() < STRAIGHT {
                        return if b.distance(c) <= SAME { vec![c] } else { vec![b, c] };
                    }
                    vec![crate::grips::crossing(a, b, c, d).unwrap_or(c)]
                })
                .collect();
            if signed_area(&inner) > SAME {
                found.push((ring, inner));
            }
        }
        // a cavity between two leaves or a slit between two walls is no room: what is narrow goes.
        // A region that lies around others (the cavity round the inner leaf of a house) is as wide
        // as what is left of it between them
        let around = |ring: &[DVec2]| (0..ring.len()).map(|k| ring[k].distance(ring[(k + 1) % ring.len()])).sum::<f64>();
        let holds = |outer: &[DVec2], other: &[DVec2]| signed_area(other) < signed_area(outer) && other.iter().all(|p| inside(outer, *p) || outer.iter().any(|q| q.distance(*p) <= SAME * 10.0));
        (0..found.len())
            .filter(|&k| {
                let (ring, inner) = &found[k];
                let within: Vec<usize> = (0..found.len()).filter(|&j| j != k && holds(ring, &found[j].0)).collect();
                // those lying in another of them are counted with it
                let islands = within.iter().filter(|&&j| !within.iter().any(|&i| i != j && holds(&found[i].0, &found[j].0)));
                let (mut area, mut edge) = (signed_area(inner), around(inner));
                for &j in islands {
                    area -= signed_area(&found[j].0);
                    edge += around(&found[j].0);
                }
                2.0 * area >= NARROW * edge
            })
            .map(|k| found[k].1.clone())
            .collect()
    }

    #[test]
    fn spaces_found_by_place_are_those_found_among_all_walls() {
        // numbers that look drawn by lot, and are the same in every run
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut lot = move |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let mut rooms = 0;
        for round in 0..150 {
            // on a coarse raster walls meet end to end, on each other and across; a small
            // shift lets some just meet and others just not
            let step = [1.0, 2.5, 0.5][round % 3];
            let bounds: Vec<Bound> = (0..12 + round % 40).map(|_| {
                let mut at = |far: u64| lot(far) as f64 * step + [0.0, 0.0, 0.0, 0.004, 0.09, -0.11][lot(6) as usize];
                let a = DVec2::new(at(9), at(9));
                let b = match round % 4 {
                    0 => DVec2::new(at(9), at(9)),
                    _ if at(2) > 0.5 => DVec2::new(at(9), a.y),
                    _ => DVec2::new(a.x, at(9)),
                };
                let half = [0.05, 0.1, 0.15][lot(3) as usize];
                Bound { a, b, half, reach: half + [0.0, 0.2][lot(2) as usize] }
            }).chain((round % 5 == 0).then(|| wall((-9000.0, 3.0), (9000.0, 3.001)))).collect();
            let found = regions(&bounds);
            assert_eq!(found, plainly(&bounds), "round {round}");
            rooms += found.len();
        }
        assert!(rooms > 300, "{rooms}");
    }

    #[test]
    fn the_rooms_of_a_large_storey_are_all_found() {
        // 60 by 60 rooms of 4 by 4 m, a wall for every side: 7320 walls
        let mut walls = Vec::new();
        for i in 0..=60 {
            for k in 0..60 {
                let (i, k) = (f64::from(i) * 4.0, f64::from(k) * 4.0);
                walls.push(wall((k, i), (k + 4.0, i)));
                walls.push(wall((i, k), (i, k + 4.0)));
            }
        }
        let found = regions(&walls);
        assert_eq!(found.len(), 3600);
        assert!(found.iter().all(|r| (signed_area(r) - 3.8 * 3.8).abs() < 1e-9));
    }
}
