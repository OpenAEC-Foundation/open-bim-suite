//! The equipment of a building site, for a planning in 4D: the pile rig, the excavator, the
//! trucks that bring the piles, the cages, the formwork, the concrete and the floor slabs, the
//! concrete pump and the mobile crane. A model has none of them; they are made here as simple
//! shapes beside the foundation, a row along each of its long sides, so a task shows what stands
//! on the site while it runs.
//!
//! - **A machine** is a few elements, one per colour, all with the machine's name: a task finds
//!   the whole machine by that name.
//! - **Where it stands** follows the foundation: the box around all its piles and footings
//!   (`stages::boxed`), the machines outside it at the level of its top.

use super::stages::{boxed, boxed_along, cage_bars, Boxed, Cage, Host, Made, Mesh};
use crate::model::Layer;
use glam::{Vec2, Vec3};
use std::collections::HashMap;

const YELLOW: [f32; 3] = [0.95, 0.74, 0.1];
const DARK: [f32; 3] = [0.16, 0.16, 0.18];
const GLASS: [f32; 3] = [0.45, 0.62, 0.72];
const BLUE: [f32; 3] = [0.2, 0.4, 0.68];
const BED: [f32; 3] = [0.4, 0.42, 0.45];
const CONCRETE: [f32; 3] = [0.72, 0.72, 0.7];
const WOOD: [f32; 3] = [0.86, 0.7, 0.42];
const RUST: [f32; 3] = [0.72, 0.33, 0.18];
const WHITE: [f32; 3] = [0.93, 0.93, 0.9];

/// The machines that are made, by name, each with the step it is for.
pub const MACHINES: [(&str, &str); 9] = [
    ("Pile rig", "Piling"),
    ("Excavator", "Cutting pile heads, sewer"),
    ("Truck with piles", "Piling"),
    ("Mobile crane", "Cages, floors, walls and roof"),
    ("Truck with cages", "Reinforcement"),
    ("Truck with formwork", "Formwork"),
    ("Truck mixer", "Pouring"),
    ("Concrete pump", "Pouring"),
    ("Truck with floor slabs", "Floors"),
];

/// A machine in the making: where it stands (x ahead, y to its left, z up from the ground) and
/// its parts by colour.
struct Machine {
    at: Vec3,
    ahead: Vec3,
    left: Vec3,
    parts: Vec<([f32; 3], Mesh)>,
}

impl Machine {
    fn new(at: Vec3, ahead: Vec2) -> Self {
        let ahead = ahead.normalize_or(Vec2::X);
        Machine { at, ahead: ahead.extend(0.0), left: ahead.perp().extend(0.0), parts: Vec::new() }
    }

    fn p(&self, [x, y, z]: [f32; 3]) -> Vec3 {
        self.at + self.ahead * x + self.left * y + Vec3::Z * z
    }

    fn part(&mut self, colour: [f32; 3]) -> &mut Mesh {
        let k = self.parts.iter().position(|(c, _)| *c == colour).unwrap_or_else(|| {
            self.parts.push((colour, Mesh::default()));
            self.parts.len() - 1
        });
        &mut self.parts[k].1
    }

    /// A block from `min` to `max`.
    fn block(&mut self, colour: [f32; 3], min: [f32; 3], max: [f32; 3]) {
        let middle = self.p([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0]);
        let (x, y, z) = (self.ahead * (max[0] - min[0]) / 2.0, self.left * (max[1] - min[1]) / 2.0, Vec3::Z * (max[2] - min[2]) / 2.0);
        self.part(colour).block(middle, x, y, z);
    }

    /// A round bar through `points`.
    fn rod(&mut self, colour: [f32; 3], points: &[[f32; 3]], radius: f32, sides: u32) {
        let points: Vec<Vec3> = points.iter().map(|p| self.p(*p)).collect();
        let mesh = self.part(colour);
        points.windows(2).for_each(|w| mesh.rod(w[0], w[1], radius, sides));
    }

    /// A pair of wheels at every `x`, `half` from the middle to their outsides.
    fn wheels(&mut self, xs: &[f32], half: f32) {
        for &x in xs {
            for side in [-1.0f32, 1.0] {
                self.rod(DARK, &[[x, side * (half - 0.35), 0.5], [x, side * half, 0.5]], 0.5, 12);
            }
        }
    }

    /// A pair of tracks `length` long, `half` from the middle to their outsides, `high` high.
    fn tracks(&mut self, length: f32, half: f32, high: f32) {
        for side in [-1.0f32, 1.0] {
            let (a, b) = (side * (half - 0.55), side * half);
            self.block(DARK, [-length / 2.0, a.min(b), 0.0], [length / 2.0, a.max(b), high]);
        }
    }

    /// Feet that stand out to both sides at every `x`.
    fn outriggers(&mut self, xs: &[f32], reach: f32) {
        for &x in xs {
            self.block(DARK, [x - 0.2, -reach, 0.35], [x + 0.2, reach, 0.6]);
            for side in [-1.0f32, 1.0] {
                self.block(DARK, [x - 0.4, side * reach - 0.4, 0.0], [x + 0.4, side * reach + 0.4, 0.35]);
            }
        }
    }
}

/// A truck `length` long: its chassis, its wheels, its cab and its bed. The bed runs from the
/// back to 2.4 m behind the front, its top 1.15 m over the ground.
fn truck(at: Vec3, ahead: Vec2, length: f32) -> Machine {
    let mut m = Machine::new(at, ahead);
    let h = length / 2.0;
    m.block(DARK, [-h, -1.0, 0.55], [h, 1.0, 0.95]);
    let mut axles = vec![h - 1.3, -h + 1.2, -h + 2.5];
    if length > 12.0 {
        axles.extend([-h + 3.8, h - 4.6]);
    }
    m.wheels(&axles, 1.25);
    m.block(BLUE, [h - 2.1, -1.25, 0.95], [h, 1.25, 3.0]);
    m.block(GLASS, [h - 1.2, -1.27, 2.0], [h + 0.02, 1.27, 2.7]);
    m.block(BED, [-h, -1.25, 0.95], [h - 2.4, 1.25, 1.15]);
    m
}

fn pile_rig(at: Vec3, ahead: Vec2) -> Machine {
    let mut m = Machine::new(at, ahead);
    m.tracks(5.2, 1.6, 0.95);
    m.block(YELLOW, [-3.0, -1.5, 1.05], [1.2, 1.5, 2.6]);
    m.block(GLASS, [0.3, 0.5, 2.6], [1.25, 1.52, 3.5]);
    m.block(DARK, [-3.6, -1.4, 1.05], [-3.0, 1.4, 2.4]);
    // the leader, its stays, the hammer on it and the pile under the hammer
    m.block(YELLOW, [2.5, -0.3, 0.2], [3.1, 0.3, 24.0]);
    for side in [-1.0f32, 1.0] {
        m.rod(YELLOW, &[[-2.5, side * 1.2, 2.6], [2.8, side * 0.2, 17.0]], 0.08, 8);
    }
    m.block(DARK, [3.1, -0.4, 17.5], [3.9, 0.4, 21.0]);
    m.block(CONCRETE, [3.35, -0.15, 1.0], [3.65, 0.15, 17.5]);
    m
}

fn excavator(at: Vec3, ahead: Vec2) -> Machine {
    let mut m = Machine::new(at, ahead);
    m.tracks(3.8, 1.3, 0.85);
    m.block(YELLOW, [-1.7, -1.25, 0.95], [1.3, 1.25, 2.1]);
    m.block(GLASS, [0.0, 0.3, 2.1], [1.3, 1.25, 3.0]);
    m.block(DARK, [-2.1, -1.2, 0.95], [-1.7, 1.2, 1.9]);
    m.rod(YELLOW, &[[1.0, -0.3, 1.9], [3.6, -0.3, 4.8], [6.0, -0.3, 2.2]], 0.18, 8);
    m.block(DARK, [5.6, -0.7, 1.2], [6.4, 0.1, 2.2]);
    m
}

fn crane(at: Vec3, ahead: Vec2) -> Machine {
    let mut m = Machine::new(at, ahead);
    m.block(YELLOW, [-6.0, -1.3, 0.6], [6.0, 1.3, 1.5]);
    m.wheels(&[4.6, 3.0, -2.6, -4.2], 1.3);
    m.block(YELLOW, [4.2, -1.3, 1.5], [6.0, 1.3, 2.6]);
    m.block(GLASS, [5.0, -1.32, 1.9], [6.02, 1.32, 2.5]);
    m.block(YELLOW, [-3.5, -1.3, 1.5], [0.5, 1.3, 2.9]);
    m.block(DARK, [-5.0, -1.4, 1.5], [-3.5, 1.4, 2.9]);
    m.outriggers(&[3.5, -3.2], 3.6);
    // the boom over the work, its line and its hook
    m.rod(YELLOW, &[[-0.5, 0.0, 3.0], [-0.5, 12.0, 24.0]], 0.4, 8);
    m.rod(DARK, &[[-0.5, 12.0, 24.0], [-0.5, 12.0, 10.0]], 0.03, 6);
    m.block(DARK, [-0.8, 11.7, 9.4], [-0.2, 12.3, 10.0]);
    m
}

fn pump(at: Vec3, ahead: Vec2) -> Machine {
    let mut m = truck(at, ahead, 10.0);
    m.outriggers(&[2.2, -3.4], 3.2);
    m.block(WHITE, [1.2, -0.5, 1.15], [2.2, 0.5, 2.2]);
    m.rod(WHITE, &[[1.7, 0.0, 2.2], [1.7, 1.5, 11.0], [0.7, 9.0, 14.0], [-0.3, 15.0, 9.0]], 0.14, 8);
    m.rod(DARK, &[[-0.3, 15.0, 9.0], [-0.3, 15.0, 5.5]], 0.08, 8);
    m
}

/// Where a machine stands when the project says so: its middle seen from above (none: where it
/// stands of itself) and how far it is turned from the way it stands of itself (degrees).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Place {
    pub at: Option<Vec2>,
    pub turned: f32,
}

/// What stands on a site beside the machines, as a drawing of the site has it: a cabin, a
/// container, a place to store or to unload. Its outline seen from above (corners in order, no
/// dents), how high it is and its colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub name: String,
    pub outline: Vec<Vec2>,
    pub height: f32,
    pub colour: [f32; 3],
}

/// The block over `outline` from `low` to `high`.
fn prism(outline: &[Vec2], low: f32, high: f32) -> Mesh {
    let mut mesh = Mesh::default();
    if outline.len() < 3 || high <= low {
        return mesh;
    }
    // counted against the clock, so every face looks out
    let area: f32 = (0..outline.len()).map(|k| outline[k].perp_dot(outline[(k + 1) % outline.len()])).sum();
    let ring: Vec<Vec2> = if area < 0.0 { outline.iter().rev().copied().collect() } else { outline.to_vec() };
    let n = ring.len() as u32;
    let foot: Vec<u32> = ring.iter().map(|p| mesh.point(p.extend(low))).collect();
    let head: Vec<u32> = ring.iter().map(|p| mesh.point(p.extend(high))).collect();
    for k in 0..n as usize {
        let j = (k + 1) % n as usize;
        mesh.indices.extend([foot[k], foot[j], head[j], foot[k], head[j], head[k]]);
        if k >= 1 && j != 0 {
            mesh.indices.extend([head[0], head[k], head[j], foot[0], foot[j], foot[k]]);
        }
    }
    mesh
}

/// Where a machine was put: its name, its middle and its turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Stand {
    pub name: &'static str,
    pub at: Vec2,
    pub turned: f32,
}

/// The machine `k` of [`MACHINES`] at `at`, heading `ahead`.
fn machine(k: usize, at: Vec3, ahead: Vec2) -> Machine {
    match k {
        0 => pile_rig(at, ahead),
        1 => excavator(at, ahead),
        2 => {
            let mut piles = truck(at, ahead, 16.0);
            for (row, ys) in [&[-0.75f32, -0.25, 0.25, 0.75][..], &[-0.5, 0.0, 0.5]].into_iter().enumerate() {
                let z = 1.15 + 0.3 * row as f32;
                ys.iter().for_each(|y| piles.block(CONCRETE, [-7.7, y - 0.15, z], [5.3, y + 0.15, z + 0.3]));
            }
            piles
        }
        3 => crane(at, ahead),
        4 => {
            let mut cages = truck(at, ahead, 9.0);
            let standard = Cage { name: String::new(), width: 0.4, top: (4, 0.012), bottom: (4, 0.012), flank: (2, 0.008), stirrups: (0.008, 0.25) };
            for y in [-0.7f32, 0.0, 0.7] {
                let middle = cages.p([-1.2, y, 0.0]);
                let lying = Boxed { centre: middle.truncate(), along: cages.ahead.truncate(), length: 6.0, width: 0.4, low: middle.z + 1.15, high: middle.z + 1.75 };
                let mesh = cages.part(RUST);
                cage_bars(&lying, &standard, 0.0).iter().for_each(|bar| mesh.bar(bar));
            }
            cages
        }
        5 => {
            let mut formwork = truck(at, ahead, 9.0);
            formwork.block(WOOD, [-4.2, -1.1, 1.15], [1.8, 1.1, 1.75]);
            formwork
        }
        6 => {
            let mut mixer = truck(at, ahead, 9.0);
            mixer.rod(WHITE, &[[-3.7, 0.0, 2.9], [1.7, 0.0, 2.25]], 1.15, 14);
            mixer.block(DARK, [-4.7, -0.5, 2.6], [-3.9, 0.5, 3.6]);
            mixer
        }
        7 => pump(at, ahead),
        _ => {
            let mut slabs = truck(at, ahead, 9.0);
            for k in 0..3 {
                let z = 1.23 + 0.28 * k as f32;
                slabs.block(CONCRETE, [-4.1, -1.2, z], [1.7, 1.2, z + 0.2]);
                [-3.0f32, 0.6].iter().for_each(|x| slabs.block(WOOD, [x - 0.05, -1.2, z - 0.08], [x + 0.05, 1.2, z]));
            }
            slabs
        }
    }
}

/// The machines beside the foundation of `hosts`, as a layer: an element per machine and
/// colour. A machine stands where `places` says (by its name), else in its row beside the
/// foundation. `blocks` stand on the same level, where they are said to. Without hosts there is
/// no site to stand on. With the layer: where each machine was put, and the level they stand on.
pub fn equipment(hosts: &[Host], places: &HashMap<String, Place>, blocks: &[Block]) -> Option<(Layer, Vec<Stand>, f32)> {
    let all: Vec<Vec3> = hosts.iter().flat_map(|h| h.points.iter().copied()).collect();
    // the site runs the way most of its footing beams do, by their length, square to it counted
    // too (the way the building stands), not the way a cloud of piles happens to spread or one
    // beam askew runs; its long side is the one the rows stand along
    let beams: Vec<Boxed> = hosts.iter().filter(|h| !h.pile).filter_map(|h| boxed(&h.points)).filter(|b| b.length > 2.0 * b.width).collect();
    let with = |way: Vec2| -> f32 { beams.iter().filter(|b| { let c = b.along.dot(way).abs(); c > 0.996 || c < 0.087 }).map(|b| b.length).sum() };
    let most = beams.iter().max_by(|a, b| with(a.along).total_cmp(&with(b.along))).copied();
    let site = match most {
        Some(beam) if !all.is_empty() => {
            let site = boxed_along(&all, beam.along);
            if site.width > site.length { boxed_along(&all, beam.along.perp()) } else { site }
        }
        _ => boxed(&all)?,
    };
    let (along, across) = (site.along, site.along.perp());
    let stand = |a: f32, c: f32| site.centre + along * a + across * c;
    let (half, edge) = (site.length / 2.0, site.width / 2.0);
    // one side: the rig and the excavator face the work, the others stand along it with the work
    // to their left; the other side: the trucks of the foundation and the floors
    let near = [(4.0, 6.0, across), (3.0, 8.0, across), (16.0, 5.25, along), (12.0, 6.0, along)];
    let far = [9.0f32, 9.0, 9.0, 10.0, 9.0];
    let mut own: Vec<(Vec2, Vec2)> = Vec::new();
    let mut a = -half;
    for (length, off, ahead) in near {
        own.push((stand(a + length / 2.0, -edge - off), ahead));
        a += length + 2.0;
    }
    let mut a = half;
    for length in far {
        own.push((stand(a - length / 2.0, edge + 5.25), -along));
        a -= length + 2.0;
    }
    let mut made = Made::new("Site equipment", YELLOW, 400_000);
    let mut stands = Vec::new();
    for (k, ((name, step), (at, ahead))) in MACHINES.into_iter().zip(own).enumerate() {
        let place = places.get(name).copied().unwrap_or_default();
        let at = place.at.unwrap_or(at);
        let ahead = Vec2::from_angle(place.turned.to_radians()).rotate(ahead);
        for (colour, mesh) in machine(k, at.extend(site.high), ahead).parts {
            made.coloured(mesh, serde_json::json!({ "Name": name, "IfcType": "IfcVehicle", "Stage": "Equipment", "UsedFor": step }), colour);
        }
        stands.push(Stand { name, at, turned: place.turned });
    }
    for block in blocks {
        let props = serde_json::json!({ "Name": block.name, "IfcType": "IfcGeographicElement", "Stage": "Equipment", "Height": crate::document::metres_text(block.height, 2) });
        made.coloured(prism(&block.outline, site.high, site.high + block.height), props, block.colour);
    }
    Some((made.layer, stands, site.high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(pile: bool, min: [f32; 3], max: [f32; 3]) -> Host {
        let points = (0..8).map(|k| Vec3::new(if k & 1 == 0 { min[0] } else { max[0] }, if k & 2 == 0 { min[1] } else { max[1] }, if k & 4 == 0 { min[2] } else { max[2] })).collect();
        Host { name: "h".into(), key: "k".into(), pile, points }
    }

    #[test]
    fn the_machines_stand_beside_the_foundation_on_its_level() {
        // a foundation of 30 x 10 m, its top 0.4 m under zero
        let hosts = [host(false, [0.0, 0.0, -1.0], [30.0, 0.4, -0.4]), host(false, [0.0, 9.6, -1.0], [30.0, 10.0, -0.4]), host(true, [5.0, 0.1, -18.0], [5.2, 0.3, -1.0])];
        let (layer, stands, ground) = equipment(&hosts, &HashMap::new(), &[]).expect("a site");
        let count = stands.len();
        assert_eq!((count, ground), (MACHINES.len(), -0.4));
        let names: Vec<String> = layer.props.iter().filter_map(|(_, p)| serde_json::from_str::<serde_json::Value>(p).ok()?["Name"].as_str().map(String::from)).collect();
        for (name, _) in MACHINES {
            assert!(names.iter().any(|n| n == name), "{name} not among {names:?}");
        }
        // every corner has its colour and its normal; a machine is more than one colour
        let corners = layer.positions.len() / 3;
        assert_eq!((layer.normals.len(), layer.colors.as_ref().map(Vec::len)), (corners * 3, Some(corners)));
        assert!(layer.elements.len() > count && layer.elements.len() == layer.props.len());
        // nothing under the ground, and the bodies of the machines (not the boom of the crane or
        // of the pump, which reach over the work) outside the foundation
        let low = layer.positions.chunks_exact(3).map(|p| p[2]).fold(f32::INFINITY, f32::min);
        assert!((low + 0.4).abs() < 1e-4, "{low}");
        let inside = layer.positions.chunks_exact(3).filter(|p| p[2] < 1.6 && p[0] > 0.0 && p[0] < 30.0 && p[1] > 0.0 && p[1] < 10.0).count();
        assert_eq!(inside, 0);
        // a machine the project puts elsewhere stands there, turned as it says; the others stay
        let rig = stands[0].clone();
        let places = HashMap::from([("Pile rig".to_string(), Place { at: Some(Vec2::new(-40.0, -40.0)), turned: 90.0 })]);
        let (moved, again, _) = equipment(&hosts, &places, &[]).expect("a site");
        assert_eq!((again[0].at, again[0].turned, &again[1..]), (Vec2::new(-40.0, -40.0), 90.0, &stands[1..]));
        assert!(rig.at.distance(again[0].at) > 30.0);
        let around = moved.positions.chunks_exact(3).filter(|p| (Vec2::new(p[0], p[1]) - Vec2::new(-40.0, -40.0)).length() < 6.0).count();
        assert!(around > 100, "{around}");
        // an L of piles spreads askew, and one long beam runs askew; the rows follow what most
        // beams do, here along x and y
        let slant = Host { name: "s".into(), key: "s".into(), pile: false, points: (0..8).map(|k| Vec3::new(if k & 1 == 0 { 0.0 } else { 20.0 }, if k & 1 == 0 { 0.0 } else { 20.0 }, if k & 4 == 0 { -1.0 } else { -0.4 }) + Vec3::new(-0.2, 0.2, 0.0) * if k & 2 == 0 { -1.0 } else { 1.0 }).collect() };
        let askew = [slant, host(false, [0.0, 0.0, -1.0], [30.0, 0.4, -0.4]), host(false, [0.0, 0.0, -1.0], [0.4, 20.0, -0.4]), host(true, [0.0, 20.0, -9.0], [0.3, 20.3, -1.0]), host(true, [29.0, 0.0, -9.0], [29.3, 0.3, -1.0]), host(true, [0.0, 0.0, -9.0], [0.3, 0.3, -1.0])];
        let (_, rows, _) = equipment(&askew, &HashMap::new(), &[]).expect("a site");
        assert!((rows[2].at.y - rows[3].at.y).abs() < 1.0 && (rows[4].at.y - rows[8].at.y).abs() < 1e-3, "{rows:?}");
        // a cabin of the site's drawing stands where it is drawn, on the level of the site
        let cabin = Block { name: "Site cabin".into(), outline: vec![Vec2::new(60.0, 0.0), Vec2::new(60.0, 3.0), Vec2::new(66.0, 3.0), Vec2::new(66.0, 0.0)], height: 2.6, colour: [1.0, 0.0, 0.5] };
        let (with, _, _) = equipment(&hosts, &HashMap::new(), &[cabin]).expect("a site");
        assert_eq!(with.elements.len(), layer.elements.len() + 1);
        let said: serde_json::Value = serde_json::from_str(&with.props.last().unwrap().1).unwrap();
        assert_eq!((said["Name"].as_str(), said["IfcType"].as_str()), (Some("Site cabin"), Some("IfcGeographicElement")));
        let own: Vec<&[f32]> = with.positions.chunks_exact(3).filter(|p| p[0] >= 59.9).collect();
        let (lo, hi) = own.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p[2]), hi.max(p[2])));
        assert!(own.len() == 36 && (lo + 0.4).abs() < 1e-5 && (hi - 2.2).abs() < 1e-5, "{} {lo} {hi}", own.len());
        // its faces look out: the one on top looks up
        let up = with.normals.chunks_exact(3).zip(with.positions.chunks_exact(3)).filter(|(_, p)| p[0] >= 59.9 && p[2] > 2.0).filter(|(n, _)| n[2] > 0.9).count();
        assert_eq!(up, 6);
        // no site, no equipment
        assert!(equipment(&[], &HashMap::new(), &[]).is_none());
    }
}
