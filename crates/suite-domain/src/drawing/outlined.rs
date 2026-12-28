//! The model as a drawing at LOD 200 shows it: a beam as the box its profile fits in, a door or
//! another object as the box of its size. The box takes the place of the triangles of the element
//! and lies in its own vertices, so all that knows an element by its vertices knows the box too.

use crate::model::Model;
use glam::{DVec3, Vec3};
use std::collections::HashMap;

/// The three ways an element lies: what it is measured along, square to each other.
pub type Ways = [DVec3; 3];

/// The corners of a box and its triangles, counter-clockwise seen from outside: corner `k` is on
/// the far side of way `i` where bit `i` of `k` is set.
const BOX: [u32; 36] = [0, 2, 3, 0, 3, 1, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3, 0, 4, 6, 0, 6, 2, 1, 3, 7, 1, 7, 5];

/// The triangles of an element that are no reinforcing bar, as indices into its layer.
fn own(model: &Model, layer: usize, first: u32, count: u32) -> impl Iterator<Item = &[u32]> {
    let indices = &model.layers[layer].indices;
    indices.get(first as usize..(first + count) as usize).unwrap_or_default().chunks_exact(3).filter(move |t| !model.project.bar_at(layer, t[0]))
}

/// `model` with every element of `boxes` as the box round it along its ways. An element of fewer
/// than eight corners, or one that is flat, stays as it is. The layers without one are shared.
pub fn outlined(model: &Model, boxes: &HashMap<u64, Ways>) -> Model {
    // how far each reaches along its ways, over all the layers it is on
    let mut reach: HashMap<u64, ([f64; 3], [f64; 3])> = HashMap::new();
    let mut hosts: HashMap<u64, (usize, Vec<u32>)> = HashMap::new();
    for (l, layer) in model.layers.iter().enumerate() {
        for &(id, first, count) in &layer.elements {
            let Some(ways) = boxes.get(&id) else { continue };
            let (lo, hi) = reach.entry(id).or_insert(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
            // eight vertices of its own to hold the corners: the first it has them on one layer
            let mut corners: Vec<u32> = Vec::new();
            for &v in own(model, l, first, count).flatten() {
                let Some(at) = layer.positions.get(3 * v as usize..3 * v as usize + 3) else { continue };
                let at = Vec3::from_slice(at).as_dvec3();
                for (i, way) in ways.iter().enumerate() {
                    let along = at.dot(*way);
                    (lo[i], hi[i]) = (lo[i].min(along), hi[i].max(along));
                }
                if corners.len() < 8 && !corners.contains(&v) {
                    corners.push(v);
                }
            }
            if corners.len() == 8 {
                hosts.entry(id).or_insert((l, corners));
            }
        }
    }
    hosts.retain(|id, _| (0..3).all(|i| reach[id].1[i] - reach[id].0[i] > 1e-6));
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
                        made.indices.extend(BOX.map(|k| corners[k as usize]));
                        let (ways, (lo, hi)) = (&boxes[&id], &reach[&id]);
                        for (k, &v) in corners.iter().enumerate() {
                            let far = [0, 1, 2].map(|i| k >> i & 1 == 1);
                            let at: DVec3 = (0..3).map(|i| ways[i] * if far[i] { hi[i] } else { lo[i] }).sum();
                            made.positions[3 * v as usize..3 * v as usize + 3].copy_from_slice(&at.as_vec3().to_array());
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
        let made = outlined(&model, &HashMap::from([(2, [DVec3::X, DVec3::Y, DVec3::Z])]));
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
    fn a_model_with_nothing_to_outline_shares_its_layers() {
        let mut layer = Layer { name: "IfcBeam".into(), ..Layer::default() };
        prism(&mut layer, 1, &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
        layer.normals = vec![0.0; layer.positions.len()];
        let model = Model::new("a.ifc".into(), "IFC", vec![layer]);
        // (six corners do not hold a box)
        let made = outlined(&model, &HashMap::from([(1, [DVec3::X, DVec3::Y, DVec3::Z]), (7, [DVec3::X, DVec3::Y, DVec3::Z])]));
        assert!(made.layers.shared_with(0, &model.layers));
        assert_eq!(made.layers[0].indices, model.layers[0].indices);
    }
}
