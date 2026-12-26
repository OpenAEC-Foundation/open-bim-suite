//! glTF 2.0 (.gltf / .glb). The default scene is flattened to world space and grouped into one
//! layer per material; each node with a mesh is a pickable element with its name. glTF is Y up,
//! metres; converted to Z up. Base colour = material factor times the average colour of its
//! base-colour texture (no texture mapping yet), see-through where the material blends; without
//! the texture when it cannot be read. Triangle strips and fans are drawn as
//! triangles; point primitives (scans, photogrammetry) as dots in a point layer per material, in
//! their vertex colours. Lines are not drawn. Compressed files (Draco, meshopt, quantized, KTX2
//! textures) are first made plain by the `tiles-gltf` reader.

use super::bounds::Placed;
use super::{Loader, DEFAULT_COLOR, Source};
use crate::model::{flat_shaded, y_up_to_z_up, Layer};
use glam::{Mat3, Mat4, Vec3};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct GltfLoader;

impl Loader for GltfLoader {
    fn name(&self) -> &'static str {
        "glTF"
    }

    fn featured(&self) -> Option<u8> {
        Some(3)
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["gltf", "glb"]
    }

    fn source_y_up(&self) -> bool {
        true
    }

    fn load_with(&self, source: &Source, progress: &super::Progress) -> Result<super::Loaded, String> {
        progress.set(super::Phase::Read);
        // a splat scene (KHR_gaussian_splatting) goes to the splat reader: the glTF crate turns
        // the extension's attributes down
        let data = source.read()?;
        if splat_read::gltf::is_splat(&data) {
            let base = source.path().and_then(Path::parent).map(Path::to_path_buf);
            let path = source.path().map(Path::to_path_buf);
            let external = |uri: &str| {
                let file = referenced_file(base.as_deref()?, uri)?;
                super::check_reference(path.as_deref()?, &file).ok()?;
                std::fs::read(file).ok()
            };
            let splats = splat_read::gltf::read(&data, &external).map_err(|e| format!("{}: {e}", source.name()))?;
            return Ok(super::splat::loaded(splats, &source.stem()));
        }
        drop(data);
        let (layers, missing) = read(source)?;
        let mut project = crate::model::ProjectData::default();
        if !missing.is_empty() {
            project.info.push(("glTF textures not read".into(), missing.join(", ")));
        }
        Ok(super::Loaded { structural: Vec::new(), origin: None, layers, views: Vec::new(), project })
    }

    fn load(&self, source: &Source) -> Result<Vec<Layer>, String> {
        read(source).map(|(layers, _)| layers)
    }
}

/// The layers of a file, and which of its textures could not be read, with why.
fn read(source: &Source) -> Result<(Vec<Layer>, Vec<String>), String> {
    {
        let slice = |bytes: &[u8]| -> Result<Import, String> {
            let gltf::Gltf { document, blob } = gltf::Gltf::from_slice(bytes).map_err(|e| format!("glTF: {e}"))?;
            import(document, blob, None)
        };
        let Import { document: doc, buffers, texture_average, missing } = match (unpacked(source)?, source.path()) {
            (Some(glb), _) => slice(&glb)?,
            (None, Some(path)) => import_file(path)?,
            // bytes from the browser: .glb or .gltf with embedded buffers
            (None, None) => slice(&source.read()?)?,
        };

        // (material index (None = default material), points) -> layer under construction
        let mut layers: BTreeMap<(Option<usize>, bool), Layer> = BTreeMap::new();

        let scene = doc.default_scene().or_else(|| doc.scenes().next());
        let roots: Vec<gltf::Node> = match &scene {
            Some(s) => s.nodes().collect(),
            // no scene: the nodes no other node holds
            None => {
                let held: std::collections::HashSet<usize> = doc.nodes().flat_map(|n| n.children().map(|c| c.index()).collect::<Vec<_>>()).collect();
                doc.nodes().filter(|n| !held.contains(&n.index())).collect()
            }
        };
        let mut stack: Vec<(gltf::Node, Mat4, usize)> = roots.into_iter().map(|n| (n, Mat4::IDENTITY, 0)).collect();
        // the nodes from the root to the one at hand: one that holds itself is not placed again
        let mut above: Vec<usize> = Vec::new();
        let mut is_above = vec![false; doc.nodes().len()];
        let mut placed = Placed::default();
        while let Some((node, parent, depth)) = stack.pop() {
            for left in above.drain(depth..) {
                is_above[left] = false;
            }
            if is_above[node.index()] {
                continue;
            }
            is_above[node.index()] = true;
            above.push(node.index());
            if !placed.part() || !placed.triangles(node.mesh().map_or(0, |m| m.primitives().map(|p| elements(&p, &buffers)).sum())) {
                return Err(Placed::refusal("glTF"));
            }
            let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if let Some(mesh) = node.mesh() {
                // element ids start at 1: node index + 1
                let element = node.index() as u64 + 1;
                let mut props_in: Option<Option<usize>> = None;
                for prim in mesh.primitives() {
                    if add_primitive(&prim, world, &buffers, &texture_average, &mut layers, element) {
                        props_in.get_or_insert(prim.material().index());
                    }
                }
                if let Some(layer) = props_in.and_then(|m| layers.get_mut(&(m, false))) {
                    let mut props = serde_json::Map::new();
                    let name = node.name().or(mesh.name()).map(str::to_owned).unwrap_or_else(|| format!("Node {}", node.index()));
                    props.insert("Name".into(), name.into());
                    if let Some(m) = mesh.name() {
                        props.insert("Mesh".into(), m.into());
                    }
                    layer.props.push((element, serde_json::Value::Object(props).to_string()));
                }
            }
            for child in node.children() {
                stack.push((child, world, depth + 1));
            }
        }

        let mut out: Vec<Layer> = layers.into_values().collect();
        for layer in &mut out {
            y_up_to_z_up(&mut layer.positions);
            y_up_to_z_up(&mut layer.normals);
        }
        Ok((out, missing))
    }
}

/// The file as a plain glTF binary when it is compressed or requires extensions (`tiles-gltf`);
/// the files it refers to are read beside it, held to the work folder as `import_file` does.
fn unpacked(source: &Source) -> Result<Option<Vec<u8>>, String> {
    let bytes = source.read()?;
    let path = source.path();
    let mut resolve = |uri: &str| -> Result<Vec<u8>, String> {
        let path = path.ok_or("the files beside a glTF cannot be read here: open a .glb or a .gltf with embedded data")?;
        let file = referenced_file(path.parent().unwrap_or(Path::new("./")), uri).ok_or("unsupported URI")?;
        super::check_reference(path, &file)?;
        std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))
    };
    tiles_gltf::unpack(&bytes, &mut resolve).map_err(|e| format!("glTF: {e}"))
}

/// A glTF with its data.
struct Import {
    document: gltf::Document,
    buffers: Vec<gltf::buffer::Data>,
    /// The average colour of every image (white for one that could not be read).
    texture_average: Vec<[f32; 4]>,
    /// The images that could not be read, with why.
    missing: Vec<String>,
}

/// Reads the buffers and images of a glTF; `base` is the folder of its file.
fn import(document: gltf::Document, blob: Option<Vec<u8>>, base: Option<&Path>) -> Result<Import, String> {
    let buffers = gltf::import_buffers(&document, base, blob).map_err(|e| format!("glTF: {e}"))?;
    let (mut texture_average, mut missing) = (Vec::new(), Vec::new());
    // one by one: only their average is kept, and a model is worth showing without a texture
    for image in document.images() {
        let whole = match image.source() {
            gltf::image::Source::View { view, .. } => within(&view, &buffers).is_some(),
            gltf::image::Source::Uri { uri, .. } => readable(uri),
        };
        let read = match whole {
            true => gltf::image::Data::from_source(image.source(), base, &buffers).map_err(|e| e.to_string()),
            false => Err("damaged".to_string()),
        };
        texture_average.push(match read {
            Ok(data) => average_color(&data),
            Err(why) => {
                let name = match image.source() {
                    gltf::image::Source::Uri { uri, .. } if !uri.starts_with("data:") => uri.to_string(),
                    _ => image.name().map_or_else(|| format!("image {}", image.index()), str::to_string),
                };
                missing.push(format!("{name} ({why})"));
                [1.0; 4]
            }
        });
    }
    Ok(Import { document, buffers, texture_average, missing })
}

/// Whether the glTF crate can take a relative URI apart (it insists on UTF-8).
fn readable(uri: &str) -> bool {
    uri.contains(':') || String::from_utf8(percent_bytes(uri)).is_ok()
}

/// The bytes of a buffer view, when its buffer has them.
fn within<'b>(view: &gltf::buffer::View, buffers: &'b [gltf::buffer::Data]) -> Option<&'b [u8]> {
    buffers.get(view.buffer().index())?.0.get(view.offset()..view.offset().checked_add(view.length())?)
}

/// Whether every value of an accessor lies within the data it names, so it can be read.
fn sound(accessor: &gltf::Accessor, buffers: &[gltf::buffer::Data]) -> bool {
    let fits = |view: &gltf::buffer::View, offset: usize, count: usize, size: usize| -> bool {
        let stride = view.stride().unwrap_or(size);
        let end = || stride.checked_mul(count.checked_sub(1)?)?.checked_add(offset)?.checked_add(size);
        stride >= size && within(view, buffers).zip(end()).is_some_and(|(data, end)| end <= data.len())
    };
    let (count, size) = (accessor.count(), accessor.size());
    let base = match accessor.view() {
        Some(view) => fits(&view, accessor.offset(), count, size),
        // all zeros but for the values a sparse accessor names: that has no use beyond a few
        None => accessor.sparse().is_some() && count <= 1 << 24,
    };
    base && accessor.sparse().is_none_or(|sparse| {
        let (indices, values) = (sparse.indices(), sparse.values());
        // (its three kinds are numbered 5121, 5123 and 5125)
        let index = [1, 2, 4][(indices.index_type() as usize - 5121) / 2];
        fits(&indices.view(), indices.offset(), sparse.count(), index) && fits(&values.view(), values.offset(), sparse.count(), size)
    })
}

/// What a primitive reads: an accessor of a kind it can take, whole.
fn usable<'a>(accessor: Option<gltf::Accessor<'a>>, buffers: &[gltf::buffer::Data], kinds: &[gltf::accessor::DataType], shapes: &[gltf::accessor::Dimensions]) -> Option<gltf::Accessor<'a>> {
    accessor.filter(|a| kinds.contains(&a.data_type()) && shapes.contains(&a.dimensions()) && sound(a, buffers))
}

/// How many triangles (or points) a primitive draws at most.
fn elements(prim: &gltf::Primitive, buffers: &[gltf::buffer::Data]) -> usize {
    use gltf::mesh::Mode;
    let accessor = prim.indices().or_else(|| prim.get(&gltf::Semantic::Positions)).filter(|a| sound(a, buffers));
    let corners = accessor.map_or(0, |a| a.count());
    match prim.mode() {
        Mode::TriangleStrip | Mode::TriangleFan => corners,
        _ => corners / 3,
    }
}

/// `gltf::import`, with the files the glTF refers to (buffers, images) checked first: where the AI
/// connection is held to the work folder, they must lie in it too (`super::check_reference`).
fn import_file(path: &Path) -> Result<Import, String> {
    let gltf::Gltf { document, blob } = gltf::Gltf::open(path).map_err(|e| format!("glTF: {e}"))?;
    let base = path.parent().unwrap_or(Path::new("./"));
    let buffers = document.buffers().filter_map(|b| match b.source() {
        gltf::buffer::Source::Uri(uri) => Some(uri.to_string()),
        gltf::buffer::Source::Bin => None,
    });
    let images = document.images().filter_map(|i| match i.source() {
        gltf::image::Source::Uri { uri, .. } => Some(uri.to_string()),
        gltf::image::Source::View { .. } => None,
    });
    let uris: Vec<String> = buffers.chain(images).collect();
    for file in uris.iter().filter_map(|uri| referenced_file(base, uri)) {
        super::check_reference(path, &file).map_err(|e| format!("glTF: {e}"))?;
    }
    if let Some(uri) = document.buffers().find_map(|b| match b.source() {
        gltf::buffer::Source::Uri(uri) if !readable(uri) => Some(uri),
        _ => None,
    }) {
        return Err(format!("glTF: the file name {uri} is damaged"));
    }
    import(document, blob, Some(base))
}

/// The file a URI of a glTF names, as `gltf::import` reads it (`file:` URIs and relative paths,
/// percent-decoded); none for embedded data and schemes it does not read.
fn referenced_file(base: &Path, uri: &str) -> Option<PathBuf> {
    if !uri.contains(':') {
        return Some(base.join(percent_decoded(uri)));
    }
    uri.strip_prefix("file://").or_else(|| uri.strip_prefix("file:")).map(PathBuf::from)
}

fn percent_decoded(s: &str) -> String {
    String::from_utf8_lossy(&percent_bytes(s)).into_owned()
}

fn percent_bytes(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (b[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn add_primitive(
    prim: &gltf::Primitive,
    world: Mat4,
    buffers: &[gltf::buffer::Data],
    texture_average: &[[f32; 4]],
    layers: &mut BTreeMap<(Option<usize>, bool), Layer>,
    element: u64,
) -> bool {
    use gltf::accessor::{DataType, Dimensions};
    use gltf::mesh::Mode;
    use gltf::Semantic;
    if !matches!(prim.mode(), Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan | Mode::Points) {
        return false; // lines are not shown
    }
    let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
    // (the crate trusts what an accessor says of its data)
    if usable(prim.get(&Semantic::Positions), buffers, &[DataType::F32], &[Dimensions::Vec3]).is_none() {
        return false;
    }
    let Some(positions) = reader.read_positions() else { return false };
    let positions: Vec<[f32; 3]> = positions.collect();
    let colors: Option<Vec<[f32; 4]>> = usable(prim.get(&Semantic::Colors(0)), buffers, &[DataType::U8, DataType::U16, DataType::F32], &[Dimensions::Vec3, Dimensions::Vec4])
        .and_then(|_| reader.read_colors(0))
        .map(|c| c.into_rgba_f32().collect());
    let indices: Vec<u32> = match prim.indices() {
        Some(_) => match usable(prim.indices(), buffers, &[DataType::U8, DataType::U16, DataType::U32], &[Dimensions::Scalar]).and_then(|_| reader.read_indices()) {
            Some(i) => i.into_u32().collect(),
            None => return false,
        },
        None => (0..positions.len() as u32).collect(),
    };
    let indices: Vec<u32> = match prim.mode() {
        // every other triangle of a strip turns the other way
        Mode::TriangleStrip => (2..indices.len())
            .flat_map(|k| if k % 2 == 0 { [indices[k - 2], indices[k - 1], indices[k]] } else { [indices[k - 1], indices[k - 2], indices[k]] })
            .collect(),
        Mode::TriangleFan => (2..indices.len()).flat_map(|k| [indices[0], indices[k - 1], indices[k]]).collect(),
        _ => indices,
    };
    if prim.mode() == Mode::Points {
        add_points(prim, world, &positions, &indices, colors, texture_average, layers);
        return false;
    }
    // a placement that mirrors turns the triangles inside out: they are turned back
    let mirrored = world.determinant() < 0.0;
    let indices: Vec<u32> = indices
        .chunks_exact(3)
        .filter(|t| t.iter().all(|&i| (i as usize) < positions.len()))
        .flat_map(|t| if mirrored { [t[0], t[2], t[1]] } else { [t[0], t[1], t[2]] })
        .collect();
    let normals: Option<Vec<[f32; 3]>> = usable(prim.get(&Semantic::Normals), buffers, &[DataType::F32], &[Dimensions::Vec3]).and_then(|_| reader.read_normals()).map(|n| n.collect());

    let material = prim.material();
    let pbr = material.pbr_metallic_roughness();
    let mut base = pbr.base_color_factor();
    if let Some(tex) = pbr.base_color_texture() {
        if let Some(avg) = texture_average.get(tex.texture().source().index()) {
            for i in 0..4 {
                base[i] *= avg[i];
            }
        }
    }
    let srgb = [linear_to_srgb(base[0]), linear_to_srgb(base[1]), linear_to_srgb(base[2])];
    // see-through, when the material says its alpha counts
    let blends = material.alpha_mode() == gltf::material::AlphaMode::Blend;
    let alpha = |a: f32| if blends { (a * base[3]).clamp(0.0, 1.0) } else { 1.0 };

    // World transform; normals with the inverse transpose
    let normal_matrix = Mat3::from_mat4(world).inverse().transpose();
    let world_pos: Vec<f32> = positions
        .iter()
        .flat_map(|p| world.transform_point3(Vec3::from_array(*p)).to_array())
        .collect();

    let (pos, nor, idx, vertex_map): (Vec<f32>, Vec<f32>, Vec<u32>, Option<Vec<u32>>) = match normals {
        Some(n) if n.len() == positions.len() => {
            let nor = n
                .iter()
                .flat_map(|v| (normal_matrix * Vec3::from_array(*v)).normalize_or(Vec3::Y).to_array())
                .collect();
            (world_pos, nor, indices, None)
        }
        _ => {
            let (p, n, i) = flat_shaded(&world_pos, &indices);
            (p, n, i, Some(indices.clone()))
        }
    };

    let layer = layers.entry((material.index(), false)).or_insert_with(|| Layer {
        name: material
            .name()
            .map(str::to_owned)
            .unwrap_or_else(|| match material.index() {
                Some(i) => format!("Material {i}"),
                None => "Default".to_owned(),
            }),
        color: if material.index().is_some() { srgb } else { DEFAULT_COLOR },
        positions: Vec::new(),
        normals: Vec::new(),
        colors: None,
        ..Layer::default()
    });

    let offset = (layer.positions.len() / 3) as u32;
    let new_vertices = pos.len() / 3;

    // Vertex colours: keep per layer once any primitive has them
    let prim_colors: Option<Vec<[u8; 4]>> = colors.map(|c| {
        let to8 = |c: [f32; 4]| {
            let s = |v: f32| (linear_to_srgb(v * 1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
            [s(c[0] * base[0]), s(c[1] * base[1]), s(c[2] * base[2]), (alpha(c[3]) * 255.0).round() as u8]
        };
        match &vertex_map {
            Some(map) => map.iter().map(|&i| to8(c.get(i as usize).copied().unwrap_or([1.0; 4]))).collect(),
            None => (0..new_vertices).map(|i| to8(c.get(i).copied().unwrap_or([1.0; 4]))).collect(),
        }
    });
    let layer_color8 = layer.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let fill = [layer_color8[0], layer_color8[1], layer_color8[2], (alpha(1.0) * 255.0).round() as u8];
    let prim_colors = prim_colors.or_else(|| (fill[3] < 255).then(|| vec![fill; new_vertices]));
    match (&mut layer.colors, prim_colors) {
        (Some(existing), Some(c)) => existing.extend(c),
        (Some(existing), None) => existing.extend(std::iter::repeat_n(fill, new_vertices)),
        (None, Some(c)) => {
            let mut all = vec![fill; offset as usize];
            all.extend(c);
            layer.colors = Some(all);
        }
        (None, None) => {}
    }

    layer.positions.extend_from_slice(&pos);
    layer.normals.extend_from_slice(&nor);
    let first = layer.indices.len() as u32;
    layer.indices.extend(idx.into_iter().map(|i| i + offset));
    let count = layer.indices.len() as u32 - first;
    if count > 0 {
        layer.elements.push((element, first, count));
    }
    count > 0
}

/// A point primitive: its points (by index) into the point layer of its material.
fn add_points(
    prim: &gltf::Primitive,
    world: Mat4,
    positions: &[[f32; 3]],
    indices: &[u32],
    colors: Option<Vec<[f32; 4]>>,
    texture_average: &[[f32; 4]],
    layers: &mut BTreeMap<(Option<usize>, bool), Layer>,
) {
    let material = prim.material();
    let pbr = material.pbr_metallic_roughness();
    let mut base = pbr.base_color_factor();
    if let Some(tex) = pbr.base_color_texture() {
        if let Some(avg) = texture_average.get(tex.texture().source().index()) {
            for i in 0..4 {
                base[i] *= avg[i];
            }
        }
    }
    let srgb = [linear_to_srgb(base[0]), linear_to_srgb(base[1]), linear_to_srgb(base[2])];
    let layer = layers.entry((material.index(), true)).or_insert_with(|| Layer {
        name: format!(
            "{} (points)",
            material.name().map(str::to_owned).unwrap_or_else(|| match material.index() {
                Some(i) => format!("Material {i}"),
                None => "Default".to_owned(),
            })
        ),
        color: if material.index().is_some() { srgb } else { DEFAULT_COLOR },
        colors: Some(Vec::new()),
        points: true,
        ..Layer::default()
    });
    let fill = layer.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    for &i in indices {
        let Some(p) = positions.get(i as usize) else { continue };
        layer.positions.extend_from_slice(&world.transform_point3(Vec3::from_array(*p)).to_array());
        let c = match colors.as_ref().and_then(|c| c.get(i as usize)) {
            Some(c) => [0, 1, 2].map(|k| (linear_to_srgb(c[k] * base[k]) * 255.0).round() as u8),
            None => fill,
        };
        layer.colors.as_mut().unwrap().push([c[0], c[1], c[2], 255]);
    }
}

fn linear_to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Average linear colour of an image (sampled), so textured materials get a plausible tint.
fn average_color(image: &gltf::image::Data) -> [f32; 4] {
    use gltf::image::Format;
    let channels = match image.format {
        Format::R8 => 1,
        Format::R8G8 => 2,
        Format::R8G8B8 => 3,
        Format::R8G8B8A8 => 4,
        _ => return [1.0; 4],
    };
    let pixels = image.pixels.len() / channels;
    if pixels == 0 {
        return [1.0; 4];
    }
    let step = (pixels / 65_536).max(1);
    let mut sum = [0.0f64; 3];
    let mut n = 0.0f64;
    for p in (0..pixels).step_by(step) {
        let px = &image.pixels[p * channels..p * channels + channels];
        for c in 0..3 {
            let v = px[c.min(channels - 1)] as f32 / 255.0;
            sum[c] += srgb_to_linear(v) as f64;
        }
        n += 1.0;
    }
    [(sum[0] / n) as f32, (sum[1] / n) as f32, (sum[2] / n) as f32, 1.0]
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::{Path, PathBuf};

    /// The files a glTF refers to, as the importer reads them (and the work folder checks them).
    #[test]
    fn finds_the_files_a_gltf_refers_to() {
        let base = Path::new("/openaec/project");
        let r = |uri: &str| super::referenced_file(base, uri);
        assert_eq!(r("model.bin"), Some(base.join("model.bin")));
        assert_eq!(r("../../home/user/x.bin"), Some(base.join("../../home/user/x.bin")));
        assert_eq!(r("%2e%2e/secret%20file.bin"), Some(base.join("../secret file.bin")));
        assert_eq!(r("file:///home/user/.config/secret"), Some(PathBuf::from("/home/user/.config/secret")));
        assert_eq!(r("file:/etc/passwd"), Some(PathBuf::from("/etc/passwd")));
        assert_eq!(r("data:application/octet-stream;base64,AAAA"), None);
        assert_eq!(super::percent_decoded("a%2"), "a%2");
    }

    /// A minimal glTF with one Y-up triangle standing in the XY plane (embedded base64 buffer).
    #[test]
    fn loads_embedded_triangle_and_converts_to_z_up() {
        // positions (0,0,0) (1,0,0) (0,1,0) as f32
        let mut bytes = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let b64 = base64_encode(&bytes);
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],"scene":0,
            "nodes":[{{"mesh":0}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0}}]}}],
            "materials":[{{"name":"Red","pbrMetallicRoughness":{{"baseColorFactor":[1,0,0,1]}}}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}}],
            "buffers":[{{"byteLength":36,"uri":"data:application/octet-stream;base64,{b64}"}}]}}"#
        );
        let dir = std::env::temp_dir().join(format!("o3v-iced-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tri.gltf");
        std::fs::write(&path, json).unwrap();
        let model = crate::loaders::load(&path).expect("gltf");
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(model.layers.len(), 1);
        assert_eq!(model.layers[0].name, "Red");
        assert_eq!(model.triangle_count(), 1);
        // Y up (0,1,0) -> Z up (0,0,1)
        assert_eq!(model.bounds.max, [1.0, 0.0, 1.0]);
        assert!(model.layers[0].color[0] > 0.99 && model.layers[0].color[1] < 0.01);
        // the node is a pickable element; unnamed, so "Node <index>"
        assert_eq!(model.layers[0].elements, vec![(1, 0, 3)]);
        assert_eq!(model.element_props(1), vec![("Name".to_string(), "Node 0".to_string())]);
    }

    /// A Draco-compressed glTF (Khronos sample "Box"): decoded, a unit cube of 12 triangles.
    #[test]
    fn loads_draco_compressed_box() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-models/gltf-draco/Box.gltf"));
        let model = crate::loaders::load(&path).expect("draco glTF");
        assert_eq!(model.triangle_count(), 12);
        assert!((model.bounds.max[0] - 0.5).abs() < 1e-3 && (model.bounds.min[2] + 0.5).abs() < 1e-3, "{:?}", model.bounds);
    }

    /// A glTF of four points (mode 0) with colours, and the same four as a triangle strip.
    #[test]
    fn loads_points_and_triangle_strips() {
        let mut bytes = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for c in [1.0f32, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0] {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0,1]}}],"scene":0,
            "nodes":[{{"mesh":0}},{{"mesh":1,"translation":[0,0,5]}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"COLOR_0":1}},"mode":0}}]}},{{"primitives":[{{"attributes":{{"POSITION":0}},"mode":5}}]}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},
                         {{"bufferView":1,"componentType":5126,"count":4,"type":"VEC4"}}],
            "bufferViews":[{{"buffer":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":64}}],
            "buffers":[{{"byteLength":112,"uri":"data:application/octet-stream;base64,{}"}}]}}"#,
            base64_encode(&bytes)
        );
        let source = crate::loaders::Source::Bytes { name: "scan.gltf".into(), data: std::sync::Arc::new(json.into_bytes()) };
        let model = crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("gltf");
        let names: Vec<&str> = model.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Default", "Default (points)"]);
        assert_eq!((model.triangle_count(), model.point_count()), (2, 4));
        let points = &model.layers[1];
        assert_eq!(points.colors.as_ref().unwrap()[1], [0, 255, 0, 255]);
        // Y up: the point at y = 1 is at z = 1
        assert_eq!(&points.positions[6..9], &[0.0, 0.0, 1.0]);
    }

    /// A triangle of 1 by 1 m in the XY plane facing +Z (with a red corner, in COLOR_0), with
    /// these nodes, materials and whatever else.
    pub(in crate::loaders) fn triangle(nodes: &str, rest: &str) -> String {
        let mut bytes = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for i in [0u16, 1, 2, 0] {
            bytes.extend_from_slice(&i.to_le_bytes());
        }
        bytes.extend([255, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255]);
        format!(
            r#"{{"asset":{{"version":"2.0"}},"nodes":{nodes},{rest}
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}},{{"primitives":[{{"attributes":{{"POSITION":0,"COLOR_0":2}},"indices":1}}]}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}},{{"bufferView":2,"componentType":5121,"normalized":true,"count":3,"type":"VEC4"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}},{{"buffer":0,"byteOffset":44,"byteLength":12}}],
            "buffers":[{{"byteLength":56,"uri":"data:application/octet-stream;base64,{}"}}]}}"#,
            base64_encode(&bytes)
        )
    }

    fn open(json: &str) -> crate::model::Model {
        let source = crate::loaders::Source::Bytes { name: "part.gltf".into(), data: std::sync::Arc::new(json.as_bytes().to_vec()) };
        crate::loaders::load_with(&source, &crate::loaders::Progress::default()).expect("glTF")
    }

    #[test]
    fn a_mirrored_node_keeps_its_faces_outward() {
        let model = open(&triangle(r#"[{"mesh":0},{"mesh":0,"scale":[-1,1,1]}]"#, r#""materials":[{}],"#));
        let layer = &model.layers[0];
        assert_eq!(layer.triangle_count(), 2);
        for t in layer.indices.chunks_exact(3) {
            let p = |i: u32| glam::Vec3::from_slice(&layer.positions[3 * i as usize..]);
            let face = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).normalize();
            // +Z of the file is -Y here
            assert!((face - glam::Vec3::NEG_Y).length() < 1e-6, "{face}");
            assert_eq!(glam::Vec3::from_slice(&layer.normals[3 * t[0] as usize..]), face);
        }
    }

    #[test]
    fn a_material_that_blends_is_see_through_and_a_texture_that_is_not_there_costs_no_model() {
        let glass = r#""materials":[{"alphaMode":"BLEND","pbrMetallicRoughness":{"baseColorFactor":[0,0,1,0.25],"baseColorTexture":{"index":0}}}],"textures":[{"source":0}],"images":[{"uri":"gone.png"}],"#;
        let model = open(&triangle(r#"[{"mesh":0}]"#, glass));
        assert_eq!(model.layers[0].colors.as_ref().unwrap(), &vec![[0, 0, 255, 64]; 3]);
        assert!(model.project.info.iter().any(|(k, v)| k == "glTF textures not read" && v.starts_with("gone.png")), "{:?}", model.project.info);
        // without a mode the alpha does not count
        let model = open(&triangle(r#"[{"mesh":0}]"#, &glass.replace(r#""alphaMode":"BLEND","#, "")));
        assert!(model.layers[0].colors.is_none());
    }

    #[test]
    fn a_file_without_a_scene_places_every_node_once_and_a_node_that_holds_itself_ends() {
        let model = open(&triangle(r#"[{"mesh":1},{"children":[0],"translation":[5,0,0]}]"#, r#""materials":[{}],"#));
        assert_eq!(model.triangle_count(), 1);
        assert_eq!((model.bounds.min[0], model.bounds.max[0]), (5.0, 6.0));
        assert_eq!(model.layers[0].colors.as_ref().unwrap()[0], [255, 0, 0, 255]);
        let model = open(&triangle(r#"[{"mesh":0,"children":[1,1]},{"mesh":1,"children":[0,1]}]"#, r#""materials":[{}],"scene":0,"scenes":[{"nodes":[0]}],"#));
        assert_eq!(model.triangle_count(), 3);
    }

    fn base64_encode(data: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
}
