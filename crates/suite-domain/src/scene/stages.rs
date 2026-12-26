//! What building a foundation needs beside the foundation itself, made from its piles and its
//! footings: the length a pile is driven over its head and cut off again, the starter bars that
//! stand out of it then, the reinforcement cage of a footing beam and the formwork around it.
//! A model has the finished work; a planning in 4D shows these too, each for as long as its step
//! lasts.
//!
//! - **A cage** follows a standard of the project (`Cage`): for a width of beam the bars at the
//!   top, at the bottom and along the flanks, and the stirrups with their spacing. A beam takes
//!   the cage of its width, else the first (the one a drawing calls "unless stated otherwise").
//! - **What is made** is a model of its own: an element per pile and per footing for each aid,
//!   named after its host, so a task finds them by a part of that name.

use crate::model::{flat_shaded, Layer};
use glam::{Vec2, Vec3};

/// The reinforcement of a beam of one width (metres): bars as (how many, diameter), stirrups as
/// (diameter, spacing).
#[derive(Debug, Clone, PartialEq)]
pub struct Cage {
    pub name: String,
    pub width: f32,
    pub top: (u32, f32),
    pub bottom: (u32, f32),
    /// Along the flanks, both together.
    pub flank: (u32, f32),
    pub stirrups: (f32, f32),
}

/// The sizes the aids are made with (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The concrete over the stirrups.
    pub cover: f32,
    /// How far a pile is driven over its head.
    pub overlength: f32,
    /// How far the starter bars stand out of a pile's head.
    pub starters: f32,
    /// How thick a panel of the formwork is.
    pub formwork: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { cover: 0.035, overlength: 0.6, starters: 0.4, formwork: 0.018 }
    }
}

/// A pile or a footing of the model: its corners as the view shows them.
#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    /// What a file knows it by (its GlobalId), kept with what is made of it.
    pub key: String,
    pub pile: bool,
    pub points: Vec<Vec3>,
}

/// The box around a host, turned the way the host runs: its middle seen from above, the way it
/// runs, how long and how wide it is, and its foot and its top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boxed {
    pub centre: Vec2,
    pub along: Vec2,
    pub length: f32,
    pub width: f32,
    pub low: f32,
    pub high: f32,
}

impl Boxed {
    /// The point `a` along, `c` across and at height `z`.
    pub fn at(&self, a: f32, c: f32, z: f32) -> Vec3 {
        (self.centre + self.along * a + self.along.perp() * c).extend(z)
    }
}

/// The box around `points`, turned the way they spread most.
pub fn boxed(points: &[Vec3]) -> Option<Boxed> {
    if points.is_empty() {
        return None;
    }
    let flat: Vec<Vec2> = points.iter().map(|p| p.truncate()).collect();
    let mean = flat.iter().sum::<Vec2>() / flat.len() as f32;
    let (mut xx, mut xy, mut yy) = (0.0f64, 0.0f64, 0.0f64);
    for p in &flat {
        let d = (*p - mean).as_dvec2();
        xx += d.x * d.x;
        xy += d.x * d.y;
        yy += d.y * d.y;
    }
    Some(boxed_along(points, Vec2::from_angle((0.5 * (2.0 * xy).atan2(xx - yy)) as f32)))
}

/// The box around `points` (not none), turned the way `along` runs.
pub fn boxed_along(points: &[Vec3], along: Vec2) -> Boxed {
    let flat: Vec<Vec2> = points.iter().map(|p| p.truncate()).collect();
    let reach = |axis: Vec2| flat.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.dot(axis)), hi.max(p.dot(axis))));
    let ((a0, a1), (c0, c1)) = (reach(along), reach(along.perp()));
    let (low, high) = points.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p.z), hi.max(p.z)));
    Boxed { centre: along * ((a0 + a1) / 2.0) + along.perp() * ((c0 + c1) / 2.0), along, length: a1 - a0, width: c1 - c0, low, high }
}

/// The cage of a beam `width` wide: the one of that width (within 30 mm), else the first.
pub fn cage_for(width: f32, cages: &[Cage]) -> Option<&Cage> {
    cages.iter().filter(|c| (c.width - width).abs() <= 0.03).min_by(|a, b| (a.width - width).abs().total_cmp(&(b.width - width).abs())).or(cages.first())
}

/// A bar: the points it runs through, its diameter, and whether it closes on itself (a stirrup).
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub path: Vec<Vec3>,
    pub diameter: f32,
    pub closed: bool,
}

/// The bars of `cage` in the beam `b`: those along it at the top, the bottom and the flanks,
/// inside the stirrups, and the stirrups from end to end at their spacing.
pub fn cage_bars(b: &Boxed, cage: &Cage, cover: f32) -> Vec<Bar> {
    let (ds, spacing) = cage.stirrups;
    let half = b.length / 2.0 - cover;
    let mut bars = Vec::new();
    if half <= 0.0 || b.width <= 2.0 * cover || b.high - b.low <= 2.0 * cover {
        return bars;
    }
    // inside the stirrups, a bar touches them
    let side = |d: f32| b.width / 2.0 - cover - ds - d / 2.0;
    let top = |d: f32| b.high - cover - ds - d / 2.0;
    let bottom = |d: f32| b.low + cover + ds + d / 2.0;
    let across = |n: u32, d: f32| -> Vec<f32> { (0..n).map(|k| if n == 1 { 0.0 } else { -side(d) + 2.0 * side(d) * k as f32 / (n - 1) as f32 }).collect() };
    let run = |c: f32, z: f32, d: f32| Bar { path: vec![b.at(-half, c, z), b.at(half, c, z)], diameter: d, closed: false };
    for c in across(cage.top.0, cage.top.1) {
        bars.push(run(c, top(cage.top.1), cage.top.1));
    }
    for c in across(cage.bottom.0, cage.bottom.1) {
        bars.push(run(c, bottom(cage.bottom.1), cage.bottom.1));
    }
    // along the flanks: as many on one side as on the other, spread over the height between
    let (n, d) = cage.flank;
    let each = n.div_ceil(2);
    for k in 1..=each {
        let z = bottom(d) + (top(d) - bottom(d)) * k as f32 / (each + 1) as f32;
        bars.push(run(-side(d), z, d));
        if 2 * k <= n || n % 2 == 0 {
            bars.push(run(side(d), z, d));
        }
    }
    if ds > 0.0 && spacing > 0.0 {
        let count = ((2.0 * half) / spacing).floor() as u32 + 1;
        let first = -((count - 1) as f32) * spacing / 2.0;
        let (c, lo, hi) = (b.width / 2.0 - cover - ds / 2.0, b.low + cover + ds / 2.0, b.high - cover - ds / 2.0);
        for k in 0..count {
            let a = first + k as f32 * spacing;
            bars.push(Bar { path: vec![b.at(a, -c, lo), b.at(a, c, lo), b.at(a, c, hi), b.at(a, -c, hi)], diameter: ds, closed: true });
        }
    }
    bars
}

/// A mesh in the making: corners and the triangles between them.
#[derive(Debug, Clone, Default)]
pub(super) struct Mesh {
    pub(super) positions: Vec<f32>,
    pub(super) indices: Vec<u32>,
}

impl Mesh {
    pub(super) fn point(&mut self, p: Vec3) -> u32 {
        self.positions.extend(p.to_array());
        (self.positions.len() / 3 - 1) as u32
    }

    /// A prism of `sides` sides around the line from `a` to `b`, closed at its ends.
    pub(super) fn rod(&mut self, a: Vec3, b: Vec3, radius: f32, sides: u32) {
        let Some(dir) = (b - a).try_normalize() else { return };
        let u = dir.any_orthonormal_vector();
        let v = dir.cross(u);
        let ring = |mesh: &mut Mesh, at: Vec3| -> Vec<u32> { (0..sides).map(|k| { let t = std::f32::consts::TAU * k as f32 / sides as f32; mesh.point(at + (u * t.cos() + v * t.sin()) * radius) }).collect() };
        let (foot, head) = (ring(self, a), ring(self, b));
        let (foot_mid, head_mid) = (self.point(a), self.point(b));
        for k in 0..sides as usize {
            let n = (k + 1) % sides as usize;
            self.indices.extend([foot[k], foot[n], head[n], foot[k], head[n], head[k]]);
            self.indices.extend([foot_mid, foot[n], foot[k], head_mid, head[k], head[n]]);
        }
    }

    pub(super) fn bar(&mut self, bar: &Bar) {
        let n = bar.path.len();
        for k in 0..if bar.closed { n } else { n.saturating_sub(1) } {
            self.rod(bar.path[k], bar.path[(k + 1) % n], bar.diameter / 2.0, 6);
        }
    }

    /// A block: its middle and half its size along three directions square to each other.
    pub(super) fn block(&mut self, middle: Vec3, x: Vec3, y: Vec3, z: Vec3) {
        let c: Vec<u32> = (0..8).map(|k| self.point(middle + if k & 1 == 0 { -x } else { x } + if k & 2 == 0 { -y } else { y } + if k & 4 == 0 { -z } else { z })).collect();
        for f in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
            self.indices.extend([c[f[0]], c[f[1]], c[f[2]], c[f[0]], c[f[2]], c[f[3]]]);
        }
    }
}

/// The layers of what is made, each with its elements; [`aids`] fills them.
pub(super) struct Made {
    pub(super) layer: Layer,
    next: u64,
}

impl Made {
    pub(super) fn new(name: &str, color: [f32; 3], first: u64) -> Self {
        Made { layer: Layer { name: name.into(), color, ..Layer::default() }, next: first }
    }

    /// An element of this layer: its mesh and what it says of itself.
    pub(super) fn element(&mut self, mesh: Mesh, props: serde_json::Value) {
        if mesh.indices.is_empty() {
            return;
        }
        let (positions, normals, indices) = flat_shaded(&mesh.positions, &mesh.indices);
        let base = (self.layer.positions.len() / 3) as u32;
        let first = self.layer.indices.len() as u32;
        self.layer.positions.extend(positions);
        self.layer.normals.extend(normals);
        self.layer.indices.extend(indices.iter().map(|i| i + base));
        self.layer.elements.push((self.next, first, indices.len() as u32));
        self.layer.props.push((self.next, props.to_string()));
        self.next += 1;
    }

    /// An element in a colour of its own, whatever the colour of the layer.
    pub(super) fn coloured(&mut self, mesh: Mesh, props: serde_json::Value, colour: [f32; 3]) {
        self.element(mesh, props);
        let [r, g, b] = colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        let corners = self.layer.positions.len() / 3;
        self.layer.colors.get_or_insert_with(Vec::new).resize(corners, [r, g, b, 255]);
    }
}

/// How many of each aid were made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub overlengths: usize,
    pub starters: usize,
    pub cages: usize,
    pub bars: usize,
    pub formworks: usize,
}

const BAR_NOTE: fn((u32, f32)) -> String = |(n, d)| format!("{n} \u{f8}{:.0}", d * 1000.0);

/// The aids of `hosts`: per pile the length it is driven over its head and its starter bars, per
/// footing its formwork, and per footing that is a beam (more than twice as long as wide) its
/// cage. The layers are a model of their own; every element names its host.
pub fn aids(hosts: &[Host], cages: &[Cage], settings: Settings) -> (Vec<Layer>, Counts) {
    let mut over = Made::new("Pile overlength", [0.62, 0.64, 0.66], 1);
    let mut starter = Made::new("Starter bars", [0.25, 0.22, 0.2], 100_000);
    let mut cage = Made::new("Reinforcement", [0.72, 0.33, 0.18], 200_000);
    let mut form = Made::new("Formwork", [0.86, 0.7, 0.42], 300_000);
    let mut counts = Counts::default();
    for host in hosts {
        let Some(b) = boxed(&host.points) else { continue };
        let said = |class: &str, name: String, stage: &str| serde_json::json!({ "Name": name, "IfcType": class, "Stage": stage, "Host": host.key, "HostName": host.name });
        if host.pile {
            let radius = b.length.max(b.width) / 2.0;
            let centre = b.centre.extend(b.high);
            let mut piece = Mesh::default();
            piece.rod(centre, centre + Vec3::Z * settings.overlength, radius, 16);
            over.element(piece, said("IfcPile", format!("Pile overlength \u{b7} {}", host.name), "Piling"));
            counts.overlengths += 1;
            // four bars inside the pile, from under its head to over it
            let mut bars = Mesh::default();
            let ring = (radius - 0.05).max(radius * 0.5);
            for k in 0..4 {
                let t = std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_2 * k as f32;
                let at = centre + Vec3::new(t.cos(), t.sin(), 0.0) * ring;
                bars.rod(at - Vec3::Z * 0.1, at + Vec3::Z * settings.starters, 0.008, 6);
            }
            starter.element(bars, said("IfcReinforcingBar", format!("Starter bars \u{b7} {}", host.name), "Cutting pile heads"));
            counts.starters += 1;
            continue;
        }
        // the formwork: a panel along each side, as high as the footing
        let (t, mid, half) = (settings.formwork, (b.low + b.high) / 2.0, (b.high - b.low) / 2.0);
        let (along, across, up) = (b.along.extend(0.0), b.along.perp().extend(0.0), Vec3::Z * half);
        let mut panels = Mesh::default();
        for sign in [-1.0f32, 1.0] {
            panels.block(b.at(0.0, sign * (b.width / 2.0 + t / 2.0), mid), along * (b.length / 2.0 + t), across * (t / 2.0), up);
            panels.block(b.at(sign * (b.length / 2.0 + t / 2.0), 0.0, mid), along * (t / 2.0), across * (b.width / 2.0), up);
        }
        form.element(panels, said("IfcBuildingElementProxy", format!("Formwork \u{b7} {}", host.name), "Formwork"));
        counts.formworks += 1;
        if b.length <= 2.0 * b.width {
            continue;
        }
        let Some(standard) = cage_for(b.width, cages) else { continue };
        let bars = cage_bars(&b, standard, settings.cover);
        if bars.is_empty() {
            continue;
        }
        let mut mesh = Mesh::default();
        bars.iter().for_each(|bar| mesh.bar(bar));
        let stirrups = bars.iter().filter(|bar| bar.closed).count();
        let mut props = said("IfcReinforcingBar", format!("Cage {} \u{b7} {}", standard.name, host.name), "Reinforcement");
        props["Cage"] = standard.name.clone().into();
        props["Top"] = BAR_NOTE(standard.top).into();
        props["Bottom"] = BAR_NOTE(standard.bottom).into();
        props["Flank"] = BAR_NOTE(standard.flank).into();
        props["Stirrups"] = format!("\u{f8}{:.0}-{:.0}", standard.stirrups.0 * 1000.0, standard.stirrups.1 * 1000.0).into();
        props["StirrupCount"] = stirrups.into();
        props["Length"] = crate::document::metres_text(b.length - 2.0 * settings.cover, 3).into();
        cage.element(mesh, props);
        counts.cages += 1;
        counts.bars += bars.len();
    }
    (vec![over.layer, starter.layer, cage.layer, form.layer].into_iter().filter(|l| !l.elements.is_empty()).collect(), counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corners(min: [f32; 3], max: [f32; 3]) -> Vec<Vec3> {
        (0..8).map(|k| Vec3::new(if k & 1 == 0 { min[0] } else { max[0] }, if k & 2 == 0 { min[1] } else { max[1] }, if k & 4 == 0 { min[2] } else { max[2] })).collect()
    }

    fn a() -> Cage {
        Cage { name: "A".into(), width: 0.4, top: (4, 0.012), bottom: (4, 0.012), flank: (2, 0.008), stirrups: (0.008, 0.25) }
    }

    #[test]
    fn the_box_of_a_beam_is_turned_the_way_it_runs() {
        // a beam of 6 x 0.4 x 0.6 m under 45 degrees
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let points: Vec<Vec3> = corners([0.0, -0.2, -0.6], [6.0, 0.2, 0.0]).into_iter().map(|p| Vec3::new(d * p.x - d * p.y, d * p.x + d * p.y, p.z)).collect();
        let b = boxed(&points).expect("a box");
        assert!((b.length - 6.0).abs() < 1e-4 && (b.width - 0.4).abs() < 1e-4 && (b.high - b.low - 0.6).abs() < 1e-5, "{b:?}");
        assert!((b.along.x.abs() - d).abs() < 1e-4 && b.along.x * b.along.y > 0.0, "{:?}", b.along);
        assert!((b.centre - Vec2::new(3.0 * d, 3.0 * d)).length() < 1e-4);
        assert_eq!(boxed(&[]), None);
    }

    #[test]
    fn a_cage_has_its_bars_inside_its_stirrups_and_its_stirrups_at_their_spacing() {
        let b = boxed(&corners([0.0, -0.2, -0.6], [6.0, 0.2, 0.0])).unwrap();
        let bars = cage_bars(&b, &a(), 0.035);
        let (along, stirrups): (Vec<&Bar>, Vec<&Bar>) = bars.iter().partition(|bar| !bar.closed);
        // four at the top, four at the bottom, one along each flank
        assert_eq!(along.len(), 10);
        // 5.93 m between the covers at 250 mm: 24 stirrups, the same room left at both ends
        assert_eq!(stirrups.len(), 24);
        let first = stirrups[0].path[0].x;
        let last = stirrups[23].path[0].x;
        assert!((first - 0.125).abs() < 1e-3 && (6.0 - last - 0.125).abs() < 1e-3, "{first} {last}");
        // every bar along the beam lies within the stirrups, cover and all
        let reach = 0.2 - 0.035 - 0.008;
        for bar in &along {
            let p = bar.path[0];
            assert!(p.y.abs() <= reach + 1e-5 && p.z <= -0.035 - 0.008 + 1e-5 && p.z >= -0.6 + 0.035 + 0.008 - 1e-5, "{p:?}");
            assert!((p.x - 0.035).abs() < 1e-5 && (bar.path[1].x - 5.965).abs() < 1e-5);
        }
        // the outer bars of the top touch the stirrup's corner
        let top: Vec<f32> = along.iter().filter(|bar| bar.path[0].z > -0.1).map(|bar| bar.path[0].y).collect();
        assert!((top.iter().cloned().fold(f32::INFINITY, f32::min) + reach - 0.006).abs() < 1e-5, "{top:?}");
        // a beam thinner than its covers has no cage
        assert!(cage_bars(&boxed(&corners([0.0, 0.0, 0.0], [6.0, 0.05, 0.6])).unwrap(), &a(), 0.035).is_empty());
    }

    #[test]
    fn a_beam_takes_the_cage_of_its_width_else_the_first() {
        let cages = [a(), Cage { name: "B".into(), width: 0.25, ..a() }];
        assert_eq!(cage_for(0.25, &cages).map(|c| c.name.as_str()), Some("B"));
        assert_eq!(cage_for(0.41, &cages).map(|c| c.name.as_str()), Some("A"));
        assert_eq!(cage_for(0.6, &cages).map(|c| c.name.as_str()), Some("A"));
        assert_eq!(cage_for(0.4, &[]), None);
    }

    #[test]
    fn a_pile_gets_its_overlength_and_starters_a_beam_its_cage_and_formwork() {
        let hosts = [
            Host { name: "Pile 1".into(), key: "p1".into(), pile: true, points: corners([-0.1, -0.1, -18.0], [0.1, 0.1, -1.0]) },
            Host { name: "Beam 1".into(), key: "b1".into(), pile: false, points: corners([0.0, -0.2, -1.0], [6.0, 0.2, -0.4]) },
            // a pad: formwork, no cage
            Host { name: "Pad 1".into(), key: "f1".into(), pile: false, points: corners([8.0, 0.0, -1.0], [9.0, 1.0, -0.5]) },
        ];
        let (layers, counts) = aids(&hosts, &[a()], Settings::default());
        assert_eq!(counts, Counts { overlengths: 1, starters: 1, cages: 1, bars: 34, formworks: 2 });
        assert_eq!(layers.iter().map(|l| (l.name.as_str(), l.elements.len())).collect::<Vec<_>>(), [("Pile overlength", 1), ("Starter bars", 1), ("Reinforcement", 1), ("Formwork", 2)]);
        // the overlength stands on the pile's head
        let over = &layers[0];
        let (low, high) = over.positions.chunks_exact(3).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])));
        assert!((low + 1.0).abs() < 1e-5 && (high + 0.4).abs() < 1e-5, "{low} {high}");
        // what is made says whose it is and what it is
        let cage: serde_json::Value = serde_json::from_str(&layers[2].props[0].1).unwrap();
        assert_eq!((cage["Name"].as_str(), cage["Host"].as_str(), cage["Top"].as_str(), cage["Stirrups"].as_str(), cage["StirrupCount"].as_u64()), (Some("Cage A \u{b7} Beam 1"), Some("b1"), Some("4 \u{f8}12"), Some("\u{f8}8-250"), Some(24)));
        // every layer is whole: normals for every corner, triangles within its corners
        for layer in &layers {
            assert_eq!(layer.normals.len(), layer.positions.len());
            assert!(layer.indices.iter().all(|i| (*i as usize) < layer.positions.len() / 3));
        }
    }
}
