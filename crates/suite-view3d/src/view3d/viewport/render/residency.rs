//! Draw ranges refer to the unchanged model-space chunks. Pack only needed
//! vertices into the GPU buffers, keeping picking and export independent.
use super::*;

#[derive(Default)]
pub(super) enum Resident {
    #[default]
    Full,
    Empty,
    Partial(Vec<(u32, u32, u32)>),
    /// All but what lies within closed bodies, whatever the camera sees; and the vertices of the
    /// layer that are there, in their order.
    Outer(Vec<(u32, u32, u32)>, Vec<u32>),
}

impl Resident {
    fn offset(&self, first: u32, end: u32) -> Option<u32> {
        match self {
            Self::Full => Some(first),
            Self::Empty => None,
            Self::Partial(ranges) | Self::Outer(ranges, _) => {
                let k = ranges.partition_point(|&(_, b, _)| b <= first);
                let &(a, b, base) = ranges.get(k)?;
                (first >= a && end <= b).then(|| base + (first - a))
            }
        }
    }

    /// Per vertex of a layer of `count`, its number on the card (`u32::MAX`: not there); `None`
    /// where they are numbered as in the layer.
    pub fn places(&self, count: usize) -> Option<Vec<u32>> {
        let Self::Outer(_, ids) = self else { return None };
        let mut places = vec![u32::MAX; count];
        for (k, &id) in ids.iter().enumerate() {
            places[id as usize] = k as u32;
        }
        Some(places)
    }
}

pub(super) struct MeshBuffers {
    pub state: Resident,
    pub source: Option<Vec<u32>>,
    pub origin: Vec3,
    pub cell: f32,
    /// What its vertices on the card are said to be made of; none before the rendered view.
    pub finish: Option<std::sync::Arc<Vec<u8>>>,
}

// Reuse geometry across camera changes. The allowance covers all visible mesh
// buffers, not just the unused portion. Larger scenes still trim at rest.
// Explicitly hidden layers are always evicted, even during navigation.
const REUSE_BYTES: u64 = if cfg!(target_arch = "wasm32") { 96 << 20 } else { 768 << 20 };

fn trim_at_rest(visible: bool, moving: bool, resident: u64) -> bool {
    !visible || (!moving && resident > REUSE_BYTES)
}

fn merge(ranges: &mut Vec<(u32, u32)>) -> u32 {
    ranges.sort_unstable();
    let mut n = 0;
    for i in 0..ranges.len() {
        let (a, b) = ranges[i];
        if n > 0 && a <= ranges[n - 1].1 {
            ranges[n - 1].1 = ranges[n - 1].1.max(b);
        } else {
            ranges[n] = (a, b);
            n += 1;
        }
    }
    ranges.truncate(n);
    ranges.iter().map(|(a, b)| b - a).sum()
}

fn packed(source: &[u32], ranges: &[(u32, u32)]) -> (Vec<u32>, Vec<u32>, Resident) {
    let mut ids = std::collections::HashMap::new();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut mapped = Vec::new();
    for &(a, b) in ranges {
        mapped.push((a, b, indices.len() as u32));
        for &id in &source[a as usize..b as usize] {
            indices.push(*ids.entry(id).or_insert_with(|| {
                let i = vertices.len() as u32;
                vertices.push(id);
                i
            }));
        }
    }
    (vertices, indices, Resident::Partial(mapped))
}

pub(super) fn empty(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("o3v.deferred"),
        size: 4,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::INDEX,
        mapped_at_creation: false,
    })
}

impl ScenePipeline {
    pub(super) fn prepare_meshes(
        &mut self,
        device: &wgpu::Device,
        primitive: &ScenePrimitive,
        caps: bool,
        stats: bool,
    ) {
        let Some(model) = &self.model else { return };
        // Edge and cap passes refer to the source vertex numbering.
        let whole = caps || primitive.settings.mode.edged();
        let fixed: Vec<bool> = model.layers.iter().enumerate()
            .map(|(l, layer)| primitive.visible.get(l).copied().unwrap_or(true) && (whole || !layer.lines.is_empty()))
            .collect();
        // what of the others is drawn: those are there as a whole
        let mut wanted = vec![Vec::new(); self.layers.len()];
        for &(l, a, b) in self.lit_draws.iter().chain(&self.glass_draws).chain(&self.sun_draws).filter(|d| !fixed[d.0 as usize]) {
            wanted[l as usize].push((a, b));
        }
        // what is hidden now shows a turn further on: it stays, so that turning uploads nothing
        for part in self.behind.iter().filter(|p| !fixed[p.layer as usize]) {
            let chunk = &self.layers[part.layer as usize].chunks[part.chunk as usize];
            wanted[part.layer as usize].push((chunk.start, chunk.start + chunk.end_of(part.steps)));
        }
        let resident: u64 = self.layers.iter().enumerate()
            .filter(|(l, gpu)| gpu.mesh.is_some() && primitive.visible.get(*l).copied().unwrap_or(true))
            .map(|(_, gpu)| gpu.vertices.size() + gpu.indices.size())
            .sum();
        let mut bytes = 0u64;
        let mut full_bytes = 0u64;
        let mut uploads = 0;
        for (l, gpu) in self.layers.iter_mut().enumerate() {
            let Some(mesh) = &mut gpu.mesh else { continue };
            let layer = &model.layers[l];
            let visible = primitive.visible.get(l).copied().unwrap_or(true);
            let ranges = &mut wanted[l];
            let fixed = fixed[l];
            // what no camera sees for now is not sent at all, however the rest is asked for
            let outer = fixed && layer.lines.is_empty() && self.closed.get(l) == Some(&true);
            let n = merge(ranges);
            let full = layer.vertex_count() as u64 * std::mem::size_of::<Vertex>() as u64
                + gpu.index_count as u64 * 4;
            full_bytes += full;
            let trim = trim_at_rest(visible, primitive.moving, resident);
            if !fixed && n == 0 {
                if trim {
                    if !matches!(mesh.state, Resident::Empty) {
                        gpu.vertices = empty(device);
                        gpu.indices = empty(device);
                        gpu.lines = None;
                        gpu.features = None;
                        gpu.solid = None;
                        mesh.state = Resident::Empty;
                    }
                    mesh.source = None;
                    continue;
                }
                bytes += gpu.vertices.size() + gpu.indices.size();
                continue;
            }
            // Avoid rebuilding buffers for every orbit step. At rest shrink
            // when less than half of the cached triangle range is still used.
            let used = gpu.indices.size() / 4;
            // the rendered view: they have to say what they are made of
            let finish = primitive.finishes.get(l).and_then(Option::as_ref).filter(|f| primitive.settings.mode == RenderMode::Rendered && f.len() == layer.vertex_count());
            let told = finish.is_none_or(|f| mesh.finish.as_ref().is_some_and(|m| std::sync::Arc::ptr_eq(m, f)));
            let shrink = !fixed && trim && (n as u64) * 2 < used && full >= 65536;
            let ready = if outer {
                matches!(mesh.state, Resident::Full | Resident::Outer(..))
            } else if fixed {
                matches!(mesh.state, Resident::Full)
            } else {
                ranges
                    .iter()
                    .all(|&(a, b)| mesh.state.offset(a, b).is_some())
            };
            if !ready || shrink || !told {
                if !told {
                    mesh.finish = finish.cloned();
                }
                let made_of = mesh.finish.clone();
                let units = self
                    .uploaded_units
                    .as_ref()
                    .and_then(|e| e.vertex_units.get(l))
                    .map_or(&[][..], |u| u.as_slice());
                let source = mesh.source.take().unwrap_or_else(|| {
                    chunks::chunked_with_units(layer, mesh.origin, mesh.cell, units).indices
                });
                let base = layer.color.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
                let vertex = |i: usize| Vertex {
                    position: [
                        layer.positions[i * 3],
                        layer.positions[i * 3 + 1],
                        layer.positions[i * 3 + 2],
                    ],
                    normal: layer
                        .normals
                        .get(i * 3..i * 3 + 3)
                        .map_or([0.; 3], |n| [n[0], n[1], n[2]]),
                    color: layer
                        .colors
                        .as_ref()
                        .and_then(|c| c.get(i).copied())
                        .unwrap_or([base[0], base[1], base[2], 255]),
                    unit: units.get(i).copied().unwrap_or(0) | made_of.as_ref().and_then(|f| f.get(i)).map_or(0, |f| u32::from(*f) << 24),
                };
                let (vertices, indices): (Vec<Vertex>, Vec<u32>) = if outer {
                    *ranges = gpu.chunks.iter().filter(|c| !c.inside).map(|c| (c.start, c.start + c.end_of(c.steps.len() as u32))).collect();
                    merge(ranges);
                    let (ids, indices, map) = packed(&source, ranges);
                    let vertices = ids.iter().map(|&i| vertex(i as usize)).collect();
                    mesh.state = match map {
                        Resident::Partial(ranges) => Resident::Outer(ranges, ids),
                        other => other,
                    };
                    (vertices, indices)
                } else if !fixed
                    && full >= 65536
                    && (n as u64) * 4 < (gpu.index_count as u64) * 3
                    && (trim || matches!(mesh.state, Resident::Empty))
                {
                    let (ids, indices, map) = packed(&source, ranges);
                    mesh.state = map;
                    (
                        ids.into_iter().map(|i| vertex(i as usize)).collect(),
                        indices,
                    )
                } else {
                    mesh.state = Resident::Full;
                    ((0..layer.vertex_count()).map(vertex).collect(), source)
                };
                gpu.vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("o3v.layer.vertices"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                gpu.indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("o3v.layer.indices"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
                gpu.features = None;
                gpu.solid = None;
                gpu.lines = (!layer.lines.is_empty()).then(|| {
                    (
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("o3v.layer.lines"),
                            contents: bytemuck::cast_slice(&layer.lines),
                            usage: wgpu::BufferUsages::INDEX,
                        }),
                        layer.lines.len() as u32,
                    )
                });
                uploads += 1;
            }
            bytes += gpu.vertices.size() + gpu.indices.size();
        }
        for (l, a, b) in self.lit_draws.iter_mut().chain(&mut self.glass_draws).chain(&mut self.sun_draws) {
            if let Some(mesh) = &self.layers[*l as usize].mesh {
                let start = mesh.state.offset(*a, *b).expect("prepared draw range");
                *b = start + (*b - *a);
                *a = start;
            }
        }
        if stats {
            eprintln!("mesh buffers resident={bytes} full={full_bytes} uploads={uploads}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_keeps_uploaded_layers_until_pressure_or_explicit_hide() {
        assert!(!trim_at_rest(true, false, REUSE_BYTES));
        assert!(trim_at_rest(true, false, REUSE_BYTES + 1));
        assert!(!trim_at_rest(true, true, REUSE_BYTES + 1));
        assert!(trim_at_rest(false, true, 0));
        assert!(trim_at_rest(false, false, 0));
    }

    #[test]
    fn the_vertices_that_are_there_are_found_by_their_number_in_the_layer() {
        let state = Resident::Outer(vec![(0, 3, 0)], vec![4, 1, 2]);
        assert_eq!(state.places(6), Some(vec![u32::MAX, 1, 2, u32::MAX, 0, u32::MAX]));
        assert_eq!(state.offset(0, 3), Some(0));
        assert_eq!(state.offset(3, 6), None);
        assert_eq!(Resident::Full.places(6), None);
    }

    #[test]
    fn partial_buffers_preserve_source_order_and_reuse_shared_vertices() {
        let mut ranges = vec![(9, 12), (0, 3), (0, 3), (3, 6)];
        assert_eq!(merge(&mut ranges), 9);
        let source = [3, 8, 2, 2, 8, 9, 55, 66, 77, 2, 7, 9];
        let (ids, index, map) = packed(&source, &ranges);
        assert_eq!(ids, [3, 8, 2, 9, 7]);
        assert_eq!(map.offset(3, 6), Some(3));
        assert_eq!(map.offset(6, 9), None);
        assert_eq!(map.offset(9, 12), Some(6));
        assert_eq!(
            index.iter().map(|&i| ids[i as usize]).collect::<Vec<_>>(),
            [3, 8, 2, 2, 8, 9, 2, 7, 9]
        );
    }
}
