//! The model as a drawing at LOD 200 shows it: a beam as the box its profile fits in, a door or
//! another object as the box of its size. The box takes the place of the triangles of the element
//! and lies in its own vertices, so all that knows an element by its vertices knows the box too. What
//! is more than a box (the band of a system, with its openings) brings its own triangles, which
//! are laid in the same way.

use crate::model::Model;
use glam::{DVec3, Vec3};
use std::collections::HashMap;

/// The three ways an element lies: what it is measured along, square to each other.
pub type Ways = [DVec3; 3];

/// How an element of a file can lie, of which the ways are to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lies {
    /// A member: any way.
    Any,
    /// An object: upright.
    Upright,
    /// A door or a window: upright and thin. One drawn with its leaf open is no box.
    Thin,
}

/// What an element is shown as.
#[derive(Debug, Clone)]
pub enum Outline {
    /// The box round it along its ways.
    Box(Ways),
    /// The full cylinder round it, along the last of its ways: a tube without its hollow.
    Round(Ways),
    /// A body of its own: its corners, each once, where the model lies, and its triangles.
    Body(Vec<Vec3>, Vec<u32>),
}

impl Outline {
    /// How many corners it has.
    fn corners(&self) -> usize {
        match self {
            Outline::Box(_) => 8,
            Outline::Round(_) => 2 * SIDES as usize,
            Outline::Body(corners, _) => corners.len(),
        }
    }
}

/// The corners of a box and its triangles, counter-clockwise seen from outside: corner `k` is on
/// the far side of way `i` where bit `i` of `k` is set.
const BOX: [u32; 36] = [0, 2, 3, 0, 3, 1, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3, 0, 4, 6, 0, 6, 2, 1, 3, 7, 1, 7, 5];

/// How many sides a cylinder has.
const SIDES: u32 = 24;

/// The triangles of a cylinder, counter-clockwise seen from outside: its corners go round its foot
/// first and then round its top.
fn cylinder() -> impl Iterator<Item = u32> {
    let sides = (0..SIDES).flat_map(|k| {
        let (a, b) = (k, (k + 1) % SIDES);
        [a, b, b + SIDES, a, b + SIDES, a + SIDES]
    });
    sides.chain((2..SIDES).flat_map(|k| [0, k, k - 1, SIDES, SIDES + k - 1, SIDES + k]))
}

/// The triangles of an element that are no reinforcing bar, as indices into its layer.
fn own(model: &Model, layer: usize, first: u32, count: u32) -> impl Iterator<Item = &[u32]> {
    let indices = &model.layers[layer].indices;
    indices.get(first as usize..(first + count) as usize).unwrap_or_default().chunks_exact(3).filter(move |t| !model.project.bar_at(layer, t[0]))
}

/// The ways a round member lies whose faces are `faces`, a way and its opposite being one: across,
/// across and along. None where it is not round: then a few of its sides are larger than the rest.
fn round(faces: &[(DVec3, f64)]) -> Option<Ways> {
    let first = faces.iter().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
    let other = faces.iter().map(|f| f.0).min_by(|a, b| first.dot(*a).abs().total_cmp(&first.dot(*b).abs()))?;
    let axis = first.cross(other).try_normalize()?;
    let sides: Vec<f64> = faces.iter().filter(|f| f.0.dot(axis).abs() < 0.05).map(|f| f.1).collect();
    let ends: f64 = faces.iter().filter(|f| f.0.dot(axis).abs() > 0.995).map(|f| f.1).sum();
    let (all, side): (f64, f64) = (faces.iter().map(|f| f.1).sum(), sides.iter().sum());
    let even = sides.len() >= 6 && sides.iter().all(|a| *a < 2.0 * side / sides.len() as f64);
    // (measured over its edges, that lie on the circle, and not over its flat sides)
    let turn = glam::DQuat::from_axis_angle(axis, std::f64::consts::FRAC_PI_2 / sides.len().max(1) as f64);
    let across = turn * first;
    (even && side + ends > 0.95 * all).then(|| [across, axis.cross(across), axis])
}

/// What shows the elements `ids` at LOD 200, read from the faces of their triangles: a box along
/// the way most of their area faces, the way most of it faces square to that, and the way square to
/// both. A round member is a full cylinder. A member of which much faces other ways has none, and
/// neither has an element that faces one way only, or a door that stands open.
pub fn ways(model: &Model, ids: &HashMap<u64, Lies>) -> HashMap<u64, Outline> {
    // per element the area that faces each way, a way and its opposite being one
    let mut faces: HashMap<u64, HashMap<[i32; 3], (DVec3, f64)>> = HashMap::new();
    for (l, layer) in model.layers.iter().enumerate() {
        let at = |v: u32| layer.positions.get(3 * v as usize..3 * v as usize + 3).map(|p| Vec3::from_slice(p).as_dvec3());
        for &(id, first, count) in &layer.elements {
            if !ids.contains_key(&id) {
                continue;
            }
            let faces = faces.entry(id).or_default();
            for t in own(model, l, first, count) {
                let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else { continue };
                let twice = (b - a).cross(c - a);
                let Some(mut way) = twice.try_normalize() else { continue };
                if way.z < -1e-3 || (way.z < 1e-3 && (way.x < -1e-3 || (way.x < 1e-3 && way.y < 0.0))) {
                    way = -way;
                }
                let face = faces.entry((way * 200.0).round().as_ivec3().to_array()).or_insert((DVec3::ZERO, 0.0));
                face.0 += way * twice.length();
                face.1 += twice.length();
            }
        }
    }
    let largest = |faces: &[(DVec3, f64)], square_to: Option<DVec3>| {
        faces.iter().filter(|f| square_to.is_none_or(|w| f.0.dot(w).abs() < 0.05)).max_by(|a, b| a.1.total_cmp(&b.1)).map(|f| f.0)
    };
    let mut found: HashMap<u64, Outline> = faces
        .into_iter()
        .filter_map(|(id, faces)| {
            let faces: Vec<(DVec3, f64)> = faces.into_values().filter_map(|(sum, area)| Some((sum.try_normalize()?, area))).collect();
            let member = ids[&id] == Lies::Any;
            let first = if member { largest(&faces, None)? } else { DVec3::Z };
            let across = largest(&faces, Some(first))?;
            let second = (across - first * across.dot(first)).try_normalize()?;
            let ways = [first, second, first.cross(second)];
            let (all, along) = faces.iter().fold((0.0, 0.0), |(all, along), (way, area)| (all + area, along + if ways.iter().any(|w| w.dot(*way).abs() > 0.995) { *area } else { 0.0 }));
            let shown = if !member || along > 0.6 * all { Outline::Box(ways) } else { Outline::Round(round(&faces)?) };
            Some((id, shown))
        })
        .collect();
    // how deep and how wide the thin ones are: a leaf that stands open makes one deep
    let mut reach: HashMap<u64, [(f64, f64); 2]> = HashMap::new();
    for (l, layer) in model.layers.iter().enumerate() {
        for &(id, first, count) in layer.elements.iter().filter(|e| ids.get(&e.0) == Some(&Lies::Thin)) {
            let Some(Outline::Box(ways)) = found.get(&id) else { continue };
            let reach = reach.entry(id).or_insert([(f64::INFINITY, f64::NEG_INFINITY); 2]);
            for &v in own(model, l, first, count).flatten() {
                let Some(at) = layer.positions.get(3 * v as usize..3 * v as usize + 3) else { continue };
                let at = Vec3::from_slice(at).as_dvec3();
                for (reach, way) in reach.iter_mut().zip(&ways[1..]) {
                    let along = at.dot(*way);
                    *reach = (reach.0.min(along), reach.1.max(along));
                }
            }
        }
    }
    found.retain(|id, _| reach.get(id).is_none_or(|[deep, wide]| deep.1 - deep.0 <= 0.5 * (wide.1 - wide.0)));
    found
}

/// `model` with every element of `boxes` as its outline. An element with fewer vertices than its
/// outline has corners, or one that is flat, stays as it is. The layers without one are shared.
pub fn outlined(model: &Model, boxes: &HashMap<u64, Outline>) -> Model {
    // how far each reaches along its ways, over all the layers it is on
    let mut reach: HashMap<u64, ([f64; 3], [f64; 3])> = HashMap::new();
    let mut hosts: HashMap<u64, (usize, Vec<u32>)> = HashMap::new();
    for (l, layer) in model.layers.iter().enumerate() {
        for &(id, first, count) in &layer.elements {
            let Some(shape) = boxes.get(&id) else { continue };
            let need = shape.corners();
            let (lo, hi) = reach.entry(id).or_insert(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
            // the vertices of its own to hold the corners: the first layer it has enough of them on
            let mut corners: Vec<u32> = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for &v in own(model, l, first, count).flatten() {
                let Some(at) = layer.positions.get(3 * v as usize..3 * v as usize + 3) else { continue };
                let at = Vec3::from_slice(at).as_dvec3();
                if let Outline::Box(ways) | Outline::Round(ways) = shape {
                    for (i, way) in ways.iter().enumerate() {
                        let along = at.dot(*way);
                        (lo[i], hi[i]) = (lo[i].min(along), hi[i].max(along));
                    }
                }
                if corners.len() < need && seen.insert(v) {
                    corners.push(v);
                }
            }
            if corners.len() == need {
                hosts.entry(id).or_insert((l, corners));
            }
        }
    }
    hosts.retain(|id, _| matches!(boxes[id], Outline::Body(..)) || (0..3).all(|i| reach[id].1[i] - reach[id].0[i] > 1e-6));
    let mut out = model.clone();
    let mut parts = Vec::with_capacity(model.project.parts.len());
    for (l, layer) in model.layers.iter().enumerate() {
        let mine = model.project.parts.iter().filter(|p| p.0 == l);
        if !layer.elements.iter().any(|e| hosts.contains_key(&e.0)) {
            parts.extend(mine.copied());
            continue;
        }
        let made = &mut out.layers[l];
        made.indices.clear();
        made.elements.clear();
        // where the triangles that stay went: the first and the end of each stretch, and its new first
        let mut kept: Vec<(u32, u32, u32)> = Vec::new();
        let mut done = 0u32;
        let mut keep = |indices: &mut Vec<u32>, from: u32, to: u32| {
            if from < to {
                kept.push((from, to, indices.len() as u32));
                indices.extend_from_slice(&layer.indices[from as usize..to as usize]);
            }
        };
        for &(id, first, count) in &layer.elements {
            keep(&mut made.indices, done, first);
            done = done.max(first + count);
            let start = made.indices.len() as u32;
            match hosts.get(&id) {
                None => keep(&mut made.indices, first, first + count),
                Some((host, corners)) => {
                    made.indices.extend(layer.indices[first as usize..(first + count) as usize].chunks_exact(3).filter(|t| model.project.bar_at(l, t[0])).flatten());
                    // (an element with more than one stretch on its layer is one box)
                    if *host == l && !made.elements.iter().any(|e| e.0 == id) {
                        let mut put = |v: u32, at: Vec3| made.positions[3 * v as usize..3 * v as usize + 3].copy_from_slice(&at.to_array());
                        match &boxes[&id] {
                            Outline::Box(ways) => {
                                made.indices.extend(BOX.map(|k| corners[k as usize]));
                                let (lo, hi) = &reach[&id];
                                for (k, &v) in corners.iter().enumerate() {
                                    let far = [0, 1, 2].map(|i| k >> i & 1 == 1);
                                    let at: DVec3 = (0..3).map(|i| ways[i] * if far[i] { hi[i] } else { lo[i] }).sum();
                                    put(v, at.as_vec3());
                                }
                            }
                            Outline::Round(ways) => {
                                made.indices.extend(cylinder().map(|k| corners[k as usize]));
                                let (lo, hi) = &reach[&id];
                                let [x, y] = [0, 1].map(|i| ways[i] * (lo[i] + hi[i]) / 2.0);
                                for (k, &v) in corners.iter().enumerate() {
                                    let (sin, cos) = (std::f64::consts::TAU * k as f64 / f64::from(SIDES)).sin_cos();
                                    let round = ways[0] * cos * (hi[0] - lo[0]) / 2.0 + ways[1] * sin * (hi[1] - lo[1]) / 2.0;
                                    let along = if k < SIDES as usize { lo[2] } else { hi[2] };
                                    put(v, (x + y + round + ways[2] * along).as_vec3());
                                }
                            }
                            Outline::Body(points, triangles) => {
                                made.indices.extend(triangles.iter().map(|&k| corners[k as usize]));
                                corners.iter().zip(points).for_each(|(&v, &at)| put(v, at));
                            }
                        }
                    }
                }
            }
            let count = made.indices.len() as u32 - start;
            if count > 0 {
                made.elements.push((id, start, count));
            }
        }
        keep(&mut made.indices, done, layer.indices.len() as u32);
        let moved = |first: u32| {
            let &(from, to, new) = kept.get(kept.partition_point(|k| k.0 <= first).checked_sub(1)?)?;
            (first < to).then(|| new + first - from)
        };
        made.inside = layer.inside.iter().filter_map(|&(first, count)| Some((moved(first)?, count))).collect();
        parts.extend(mine.filter_map(|&(l, first, count, material)| Some((l, moved(first)?, count, material))));
    }
    out.project.parts = parts;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{cut_at, Shown};
    use crate::model::Layer;

    /// A prism on `ring` from height 0 to 3, its triangles after what `layer` has.
    fn prism(layer: &mut Layer, id: u64, ring: &[[f32; 2]]) {
        let (first, base, n) = (layer.indices.len() as u32, layer.positions.len() as u32 / 3, ring.len() as u32);
        for z in [0.0, 3.0] {
            layer.positions.extend(ring.iter().flat_map(|p| [p[0], p[1], z]));
        }
        for k in 0..n {
            let (a, b) = (base + k, base + (k + 1) % n);
            layer.indices.extend([a, b, b + n, a, b + n, a + n]);
        }
        layer.elements.push((id, first, layer.indices.len() as u32 - first));
    }

    #[test]
    fn an_angle_is_the_box_it_fits_in_and_its_neighbours_stay() {
        let mut layer = Layer { name: "IfcColumn".into(), ..Layer::default() };
        let angle = |x: f32| [[x, 0.0], [x + 0.2, 0.0], [x + 0.2, 0.05], [x + 0.05, 0.05], [x + 0.05, 0.1], [x, 0.1]];
        for (id, x) in [(1, 0.0), (2, 1.0), (3, 2.0)] {
            prism(&mut layer, id, &angle(x));
        }
        layer.normals = vec![0.0; layer.positions.len()];
        let mut model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        let [first, count] = [model.layers[0].elements[2].1, model.layers[0].elements[2].2];
        model.project.parts = vec![(0, model.layers[0].elements[1].1, 36, 0), (0, first, count, 1)];
        let made = outlined(&model, &HashMap::from([(2, Outline::Box([DVec3::X, DVec3::Y, DVec3::Z]))]));
        let at = |m: &Model, id: u64| m.layers[0].elements.iter().find(|e| e.0 == id).copied().unwrap();
        assert_eq!((at(&made, 1).2, at(&made, 2).2, at(&made, 3).2), (36, 36, 36));
        assert_eq!(made.layers[0].positions.len(), model.layers[0].positions.len(), "the vertices keep their place");
        // the part of the box went with its triangles, that of the next one is still its own
        assert_eq!(made.project.parts, [(0, at(&made, 3).1, count, 1)]);
        let area = |m: &Model, id: u64| {
            let cut = cut_at(m, Shown::all(), 1.0);
            let loops: Vec<Vec<[f64; 2]>> = cut.fills.iter().filter(|f| f.element == Some(id)).flat_map(|f| &f.loops).map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect();
            (crate::caps::filled_area(&loops) * 1e4).round() / 1e4
        };
        assert_eq!([1, 2, 3].map(|id| area(&model, id)), [0.0125; 3]);
        assert_eq!([1, 2, 3].map(|id| area(&made, id)), [0.0125, 0.02, 0.0125]);
        // every side of the box faces out
        let (_, start, _) = at(&made, 2);
        let l = &made.layers[0];
        let p = |v: u32| Vec3::from_slice(&l.positions[3 * v as usize..3 * v as usize + 3]);
        let volume: f32 = l.indices[start as usize..start as usize + 36].chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f32>() / 6.0;
        assert!((volume - 0.06).abs() < 1e-4, "{volume}");
    }

    #[test]
    fn the_way_a_member_lies_is_read_from_its_faces() {
        let mut layer = Layer { name: "IfcColumn".into(), ..Layer::default() };
        // an angle turned by 30 degrees, and a tube of 32 sides
        let turn = glam::Vec2::from_angle(30f32.to_radians());
        let angle = [[0.0, 0.0], [0.2, 0.0], [0.2, 0.05], [0.05, 0.05], [0.05, 0.1], [0.0, 0.1]].map(|p: [f32; 2]| turn.rotate(p.into()).to_array());
        prism(&mut layer, 1, &angle);
        let tube: Vec<[f32; 2]> = (0..32).map(|k| (glam::Vec2::from_angle(std::f32::consts::TAU * k as f32 / 32.0) * 0.1 + 2.0).to_array()).collect();
        prism(&mut layer, 2, &tube);
        layer.normals = vec![0.0; layer.positions.len()];
        let model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        let found = ways(&model, &HashMap::from([(1, Lies::Any), (2, Lies::Any)]));
        assert!(matches!(found[&1], Outline::Box(_)) && matches!(found[&2], Outline::Round(_)), "what is round stays round");
        let boxed = outlined(&model, &found);
        let cut = cut_at(&boxed, Shown::all(), 1.0);
        let loops: Vec<Vec<[f64; 2]>> = cut.fills.iter().filter(|f| f.element == Some(1)).flat_map(|f| &f.loops).map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect();
        assert!((crate::caps::filled_area(&loops) - 0.02).abs() < 1e-4, "the box lies as the angle does");
        let (_, start, count) = boxed.layers[0].elements.iter().find(|e| e.0 == 2).copied().unwrap();
        let l = &boxed.layers[0];
        let far = l.indices[start as usize..(start + count) as usize].iter().map(|&v| glam::Vec2::from_slice(&l.positions[3 * v as usize..]).distance(glam::Vec2::splat(2.0))).fold(0.0, f32::max);
        assert!((far - 0.1).abs() < 1e-3, "as wide as it was: {far}");
    }

    #[test]
    fn a_door_is_a_box_unless_its_leaf_stands_open() {
        let mut layer = Layer { name: "IfcDoor".into(), ..Layer::default() };
        let block = |x: [f32; 2], y: [f32; 2]| [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]];
        // two posts and a leaf between them; and the same with the leaf turned out of the wall
        for (id, leaf) in [(1, block([0.05, 0.95], [0.03, 0.07])), (2, block([0.05, 0.09], [0.0, 0.9]))] {
            prism(&mut layer, id, &block([0.0, 0.05], [0.0, 0.1]));
            prism(&mut layer, id, &leaf);
            prism(&mut layer, id, &block([0.95, 1.0], [0.0, 0.1]));
        }
        layer.normals = vec![0.0; layer.positions.len()];
        let model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        let found = ways(&model, &HashMap::from([(1, Lies::Thin), (2, Lies::Thin)]));
        assert!(matches!(found.get(&1), Some(Outline::Box(_))) && !found.contains_key(&2), "{found:?}");
        // an appliance is a box whatever its depth
        assert!(ways(&model, &HashMap::from([(2, Lies::Upright)])).contains_key(&2));
    }

    #[test]
    fn a_body_of_its_own_takes_the_place_of_the_triangles() {
        let mut layer = Layer { name: "IfcWall".into(), ..Layer::default() };
        for (id, x) in [(1, 0.0), (2, 1.0)] {
            prism(&mut layer, id, &[[x, 0.0], [x + 0.2, 0.0], [x + 0.2, 0.05], [x + 0.05, 0.05], [x + 0.05, 0.1], [x, 0.1]]);
        }
        layer.normals = vec![0.0; layer.positions.len()];
        let model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        let body = |n: u32| Outline::Body((0..n).map(|k| Vec3::new(k as f32, 0.0, 1.0)).collect(), vec![0, 1, 2]);
        // (one with more corners than the element has vertices is not laid)
        let made = outlined(&model, &HashMap::from([(1, body(3)), (2, body(13))]));
        let l = &made.layers[0];
        assert_eq!(l.elements.iter().map(|e| (e.0, e.2)).collect::<Vec<_>>(), [(1, 3), (2, 36)]);
        let at: Vec<[f32; 3]> = l.indices[..3].iter().map(|&v| std::array::from_fn(|i| l.positions[3 * v as usize + i])).collect();
        assert_eq!(at, [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [2.0, 0.0, 1.0]]);
    }

    #[test]
    fn a_tube_is_a_full_cylinder() {
        let mut layer = Layer { name: "IfcColumn".into(), ..Layer::default() };
        // the wall of a tube of 32 sides, its outside and its inside
        let ring = |r: f32| -> Vec<[f32; 2]> { (0..32).map(|k| (glam::Vec2::from_angle(std::f32::consts::TAU * k as f32 / 32.0) * r).to_array()).collect() };
        prism(&mut layer, 1, &ring(0.1));
        prism(&mut layer, 1, &ring(0.09).into_iter().rev().collect::<Vec<_>>());
        layer.normals = vec![0.0; layer.positions.len()];
        layer.elements = vec![(1, 0, layer.indices.len() as u32)];
        let model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        let made = outlined(&model, &HashMap::from([(1, Outline::Round([DVec3::X, DVec3::Y, DVec3::Z]))]));
        let l = &made.layers[0];
        let p = |v: u32| Vec3::from_slice(&l.positions[3 * v as usize..3 * v as usize + 3]);
        let volume: f32 = l.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f32>() / 6.0;
        // (a little less than the round one: it has 24 sides)
        let full = std::f32::consts::PI * 0.01 * 3.0;
        assert!(volume > 0.98 * full && volume < full, "{volume} of {full}, its sides facing out");
        let cut = cut_at(&made, Shown::all(), 1.0);
        assert_eq!(cut.fills.iter().map(|f| f.loops.len()).collect::<Vec<_>>(), [1], "no hollow in it");
    }

    #[test]
    fn a_model_with_nothing_to_outline_shares_its_layers() {
        let mut layer = Layer { name: "IfcBeam".into(), ..Layer::default() };
        prism(&mut layer, 1, &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
        layer.normals = vec![0.0; layer.positions.len()];
        let model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        // (six corners do not hold a box)
        let made = outlined(&model, &HashMap::from([(1, Outline::Box([DVec3::X, DVec3::Y, DVec3::Z])), (7, Outline::Box([DVec3::X, DVec3::Y, DVec3::Z]))]));
        assert!(made.layers.shared_with(0, &model.layers));
        assert_eq!(made.layers[0].indices, model.layers[0].indices);
    }
}
