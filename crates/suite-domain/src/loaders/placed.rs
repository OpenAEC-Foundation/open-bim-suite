//! glTF models placed by a matrix and gathered into layers, for the formats whose reader hands
//! over glTF with placements (3D Tiles, Voyager scenes).

use super::{Loader, Source};
use crate::model::Layer;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A glTF binary held in memory, as a source for the glTF reader.
pub fn glb(bytes: Vec<u8>) -> Source {
    Source::Bytes { name: "content.glb".into(), data: Arc::new(bytes) }
}

/// Layers gathered by name over many placed models; element ids kept apart per placement.
#[derive(Default)]
pub struct Gather {
    pub layers: BTreeMap<String, Layer>,
    next_element: u64,
}

impl Gather {
    /// Reads a glTF with the app's glTF reader (Z up) and adds it once per placement
    /// (column-major 4x4, from the glTF's Z-up frame to the model's); each element gets the
    /// extra properties.
    pub fn gltf(&mut self, source: &Source, placements: &[[f64; 16]], extra: &[(&str, String)]) -> Result<(), String> {
        let mut layers = super::gltf::GltfLoader.load(source)?;
        for layer in &mut layers {
            tell(layer, extra);
        }
        let ids = layers.iter().flat_map(|l| l.elements.iter().chain(&l.line_elements).map(|e| e.0)).max().unwrap_or(0) + 1;
        let Some((last, others)) = placements.split_last() else { return Ok(()) };
        for placement in others {
            for layer in &layers {
                self.place(Cow::Borrowed(layer), Some(placement));
            }
            self.next_element += ids;
        }
        for layer in layers {
            self.place(Cow::Owned(layer), Some(last));
        }
        self.next_element += ids;
        Ok(())
    }

    /// Adds a layer under its name, its element ids moved past the ones before.
    pub fn add(&mut self, mut layer: Layer, extra: &[(&str, String)]) {
        tell(&mut layer, extra);
        self.place(Cow::Owned(layer), None);
    }

    /// Adds a layer under its name, moved by a matrix where it is: its points are written once.
    fn place(&mut self, layer: Cow<Layer>, by: Option<&[f64; 16]>) {
        let base = self.next_element;
        let (into, points, normals, indices) = match self.layers.get_mut(&layer.name) {
            Some(into) => {
                let from = (into.positions.len(), into.normals.len(), into.indices.len());
                append(into, &layer, base);
                (into, from.0, from.1, from.2)
            }
            None => {
                let mut layer = layer.into_owned();
                layer.elements.iter_mut().chain(&mut layer.line_elements).for_each(|e| e.0 += base);
                layer.props.iter_mut().for_each(|p| p.0 += base);
                (self.layers.entry(layer.name.clone()).or_insert(layer), 0, 0, 0)
            }
        };
        if let Some(m) = by {
            moved(&mut into.positions[points..], &mut into.normals[normals..], &mut into.indices[indices..], m);
        }
    }

    pub fn into_layers(self) -> Vec<Layer> {
        self.layers.into_values().collect()
    }
}

/// Writes the extra properties with those of every element of a layer.
fn tell(layer: &mut Layer, extra: &[(&str, String)]) {
    if extra.is_empty() {
        return;
    }
    for (_, props) in &mut layer.props {
        if let Ok(serde_json::Value::Object(mut map)) = serde_json::from_str::<serde_json::Value>(props) {
            for (k, v) in extra {
                map.insert((*k).to_owned(), v.clone().into());
            }
            *props = serde_json::Value::Object(map).to_string();
        }
    }
}

/// Moves points by a column-major matrix, their normals turned with it.
fn moved(positions: &mut [f32], normals: &mut [f32], indices: &mut [u32], m: &[f64; 16]) {
    for p in positions.chunks_exact_mut(3) {
        let (x, y, z) = (p[0] as f64, p[1] as f64, p[2] as f64);
        for r in 0..3 {
            p[r] = (m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r]) as f32;
        }
    }
    // normals: the inverse transpose of the 3x3 part
    let a = |c: usize, r: usize| m[c * 4 + r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(2, 1) * a(1, 2)) - a(1, 0) * (a(0, 1) * a(2, 2) - a(2, 1) * a(0, 2)) + a(2, 0) * (a(0, 1) * a(1, 2) - a(1, 1) * a(0, 2));
    if det.abs() > 1e-30 {
        // cofactor matrix = det * inverse transpose
        let cof = |r: usize, c: usize| {
            let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            a(c1, r1) * a(c2, r2) - a(c2, r1) * a(c1, r2)
        };
        for n in normals.chunks_exact_mut(3) {
            let v = [n[0] as f64, n[1] as f64, n[2] as f64];
            let mut w = [0.0; 3];
            for r in 0..3 {
                w[r] = (0..3).map(|c| cof(r, c) * v[c]).sum::<f64>() * det.signum();
            }
            let len = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt().max(1e-30);
            for r in 0..3 {
                n[r] = (w[r] / len) as f32;
            }
        }
        if det < 0.0 {
            // a mirror turns the triangles inside out
            for t in indices.chunks_exact_mut(3) {
                t.swap(1, 2);
            }
        }
    }
}

/// Appends a layer's geometry to another of the same name, its element ids moved by `base`.
fn append(into: &mut Layer, layer: &Layer, base: u64) {
    let offset = (into.positions.len() / 3) as u32;
    let first = into.indices.len() as u32;
    let first_line = into.lines.len() as u32;
    let new_vertices = layer.positions.len() / 3;
    let fill = into.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let fill = [fill[0], fill[1], fill[2], 255];
    match (&mut into.colors, &layer.colors) {
        (Some(c), Some(n)) => c.extend_from_slice(n),
        (Some(c), None) => c.extend(std::iter::repeat_n(fill, new_vertices)),
        (None, Some(n)) => {
            let mut all = vec![fill; offset as usize];
            all.extend_from_slice(n);
            into.colors = Some(all);
        }
        (None, None) => {}
    }
    into.positions.extend_from_slice(&layer.positions);
    into.normals.extend_from_slice(&layer.normals);
    into.indices.extend(layer.indices.iter().map(|i| i + offset));
    into.lines.extend(layer.lines.iter().map(|i| i + offset));
    into.elements.extend(layer.elements.iter().map(|&(id, f, n)| (id + base, f + first, n)));
    into.line_elements.extend(layer.line_elements.iter().map(|&(id, f, n)| (id + base, f + first_line, n)));
    into.props.extend(layer.props.iter().map(|(id, props)| (id + base, props.clone())));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter turn about Z and a move of 10 along X.
    const TURNED: [f64; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 0.0, 0.0, 1.0];

    #[test]
    fn placing_moves_points_and_turns_normals() {
        let layer = Layer { name: "a".into(), positions: vec![1.0, 0.0, 0.0], normals: vec![1.0, 0.0, 0.0], ..Layer::default() };
        let mut g = Gather::default();
        g.place(Cow::Borrowed(&layer), Some(&TURNED));
        g.place(Cow::Owned(layer), None);
        let layers = g.into_layers();
        assert_eq!(layers[0].positions, vec![10.0, 1.0, 0.0, 1.0, 0.0, 0.0], "the second stays where it is");
        let n = &layers[0].normals;
        assert!((n[1] - 1.0).abs() < 1e-6 && n[0].abs() < 1e-6 && n[3] == 1.0, "{n:?}");
    }

    #[test]
    fn a_mirrored_copy_turns_its_own_triangles_only_and_has_ids_of_its_own() {
        let layer = Layer {
            name: "a".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            normals: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
            indices: vec![0, 1, 2],
            elements: vec![(4, 0, 3)],
            props: vec![(4, r#"{"Name":"four"}"#.into())],
            ..Layer::default()
        };
        let mirror = [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let mut g = Gather::default();
        g.add(layer.clone(), &[("Tile", "one".into())]);
        g.next_element = 5;
        g.place(Cow::Borrowed(&layer), Some(&mirror));
        let layers = g.into_layers();
        assert_eq!(layers[0].indices, vec![0, 1, 2, 3, 5, 4]);
        assert_eq!(layers[0].elements, vec![(4, 0, 3), (9, 3, 3)]);
        assert_eq!(layers[0].props[1], (9, r#"{"Name":"four"}"#.to_string()));
        let told: serde_json::Value = serde_json::from_str(&layers[0].props[0].1).unwrap();
        assert_eq!(told, serde_json::json!({"Name": "four", "Tile": "one"}));
    }
}
