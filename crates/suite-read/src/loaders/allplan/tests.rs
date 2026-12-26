use super::*;
use std::sync::Arc;

/// A drawing file: header, `pages` empty pages, the name, and `stream` from 0xFFFC; then a
/// page table of arbitrary bytes.
pub(in crate::loaders) fn file(pages: u16, name: &str, stream: &[u8]) -> Vec<u8> {
    let mut d = vec![0x52, 0x02, 0x02, 0x00, 0xF8, 0x7F, 0x04, 0x00];
    d.extend_from_slice(&(2 * pages).to_le_bytes());
    d.extend_from_slice(&[0x08, 0x08]);
    d.resize(12 + usize::from(pages) * PAGE, 0);
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.resize(NAME_UNITS, 0x20);
    for (i, u) in units.iter().enumerate() {
        d[NAME_OFFSET + 2 * i..NAME_OFFSET + 2 * i + 2].copy_from_slice(&u.to_le_bytes());
    }
    let start = 12 + 2 * PAGE;
    d[start..start + stream.len()].copy_from_slice(stream);
    d.extend((0..64u32).map(|i| (i * 37 + 11) as u8));
    d
}

/// An element record header of `class` with length `40 + 16·n16 + 8·n8`.
fn header(class: u8, flags1: u8, n16: u16, n8: u32) -> Vec<u8> {
    let mut h = vec![0u8; HEADER];
    h[0] = 0x78;
    h[1] = flags1;
    h[4] = class;
    h[5] = 0x01;
    h[7] = 0x5C;
    h[14..16].copy_from_slice(&n16.to_le_bytes());
    h[17] = (n8 >> 16) as u8;
    h[18..20].copy_from_slice(&(n8 as u16).to_le_bytes());
    h
}

struct Spec<'a> {
    flags1: u8,
    kind: u8,
    form: u16,
    v: i32,
    e: u32,
    f: u32,
    translate: [f64; 3],
    vertices: &'a [[f64; 3]],
    topology: &'a [u8],
}

/// A class 0xC6 body record with a 12-value matrix (identity plus `translate`).
fn body(s: &Spec) -> Vec<u8> {
    let mut b = vec![0x1E, 12, 0x03, s.kind];
    b.extend([0u8; 20]);
    let mut m = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    m[9..12].copy_from_slice(&s.translate);
    m.iter().for_each(|v| b.extend(v.to_le_bytes()));
    b.extend(s.form.to_le_bytes());
    b.extend(0u16.to_le_bytes());
    b.extend(s.v.to_le_bytes());
    b.extend(s.e.to_le_bytes());
    b.extend(s.f.to_le_bytes());
    let l = if !s.topology.is_empty() {
        (s.topology.len() as u32 - 8 * s.e - 8 * s.f) / 8
    } else {
        4 * s.f.saturating_sub(2) + 2 * s.vertices.len() as u32 / 2
    };
    b.extend(l.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    if s.kind != 0 {
        b.extend([0x00, 0x00, 0x00, 0x20, 0x00, 0x20, 0x20, 0x38]);
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (i, p) in s.vertices.iter().enumerate() {
        p.iter().for_each(|c| b.extend(c.to_le_bytes()));
        if s.kind != 4 || i > 0 {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k] + s.translate[k]);
                hi[k] = hi[k].max(p[k] + s.translate[k]);
            }
        }
    }
    lo.iter().chain(&hi).for_each(|c| b.extend(c.to_le_bytes()));
    b.extend_from_slice(s.topology);
    assert_eq!(b.len() % 8, 0);
    let mut r = header(0xC6, s.flags1, 0, (b.len() / 8) as u32);
    r.extend(b);
    r
}

/// A box prism (V = −8) from `lo` to `hi`.
fn prism(flags1: u8, form: u16, lo: [f64; 3], hi: [f64; 3]) -> Vec<u8> {
    let ring = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]];
    let vertices: Vec<[f64; 3]> =
        ring.iter().map(|p| [p[0], p[1], lo[2]]).chain(ring.iter().map(|p| [p[0], p[1], hi[2]])).collect();
    body(&Spec { flags1, kind: 1, form, v: -8, e: 12, f: 6, translate: [0.0; 3], vertices: &vertices, topology: &[] })
}

/// A kind 4 body: one horizontal face 1000 × 1000 with a 500 × 500 hole, its outer loop
/// clockwise and its hole walked through reversed edges.
fn plate_with_hole(translate: [f64; 3]) -> Vec<u8> {
    let z = 5000.0;
    let vertices = [
        [1e9, 1e9, 1e9], // slot 0, unused
        [0.0, 0.0, z],
        [0.0, 1000.0, z],
        [1000.0, 1000.0, z],
        [1000.0, 0.0, z],
        [250.0, 250.0, z],
        [750.0, 250.0, z],
        [750.0, 750.0, z],
        [250.0, 750.0, z],
    ];
    let edges: [(i32, i32); 8] = [(1, 2), (2, 3), (3, 4), (4, 1), (6, 5), (7, 6), (8, 7), (5, 8)];
    let mut topology = Vec::new();
    for (a, b) in edges {
        topology.extend(a.to_le_bytes());
        topology.extend(b.to_le_bytes());
    }
    topology.extend(8.0f64.to_le_bytes());
    for k in [1.0f64, 2.0, 3.0, 4.0, -8.0, -5.0, -6.0, -7.0] {
        topology.extend(k.to_le_bytes());
    }
    body(&Spec { flags1: 0, kind: 4, form: 0x0301, v: 8, e: 8, f: 1, translate, vertices: &vertices, topology: &topology })
}

fn attribute() -> Vec<u8> {
    let mut a = vec![0x12, 0x00, 5, 0x01, 0x00, 0x00, 0xBE, 0x00];
    a.extend("Walls".encode_utf16().flat_map(u16::to_le_bytes));
    a.resize(8 + 16, 0);
    a
}

/// The stream of §7.1 plus the other cases.
pub(in crate::loaders) fn sample_stream() -> Vec<u8> {
    let mut s = Vec::new();
    let boxed = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    assert_eq!(boxed.len(), 432);
    s.extend(header(0x64, 0, 0, (boxed.len() / 8) as u32));
    s.extend(&boxed);
    s.extend(attribute());
    s.extend([0u8; 16]);
    s.extend(plate_with_hole([10000.0, 0.0, 0.0]));
    s.extend(header(0x62, 0, 0, 0));
    s.extend(header(0x82, 0, 2, 0));
    s.extend([0x11u8; 32]);
    s.extend(prism(1, 0x0301, [2000.0, 0.0, 0.0], [3000.0, 200.0, 2000.0]));
    s.extend(prism(0, FORM_CLIP, [-1e6, -1e6, -10000.0], [1e6, 1e6, 100000.0]));
    // Garbage that is no record, then a body the reader finds again.
    s.extend([0xFFu8; 24]);
    s.extend(prism(0, 0x0301, [0.0, 5000.0, -300.0], [500.0, 5500.0, 0.0]));
    s
}

fn bounds(positions: &[f32]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in positions.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

#[test]
fn damaged_files_do_not_panic() {
    let seed = file(3, "Ground floor plan", &sample_stream());
    crate::loaders::damage::assert_robust("Allplan", &seed, |bytes| {
        let source = Source::Bytes { name: "tb000151.NDW".into(), data: Arc::new(bytes.to_vec()) };
        let _ = AllplanLoader.load_with(&source, &Progress::default());
    });
}

#[test]
fn reads_the_header_name_and_bodies() {
    let data = file(3, "Ground floor plan", &sample_stream());
    let drawing = parse(&data).unwrap();
    assert_eq!(drawing.name, "Ground floor plan");
    assert_eq!(drawing.pages, 3);
    assert_eq!(drawing.bodies.len(), 4);
    assert_eq!(drawing.skipped_clip, 1);
    assert_eq!(drawing.skipped_unreadable, 0);
    let triangles: Vec<(bool, u8, usize)> =
        drawing.bodies.iter().map(|b| (b.auxiliary, b.kind, b.indices.len() / 3)).collect();
    assert_eq!(triangles, [(false, 1, 12), (false, 4, 8), (true, 1, 12), (false, 1, 12)]);
    assert_eq!(drawing.bodies[0].offset, 12 + 2 * PAGE + HEADER);
}

#[test]
fn splits_solid_and_auxiliary_layers_in_metres() {
    let data = file(3, "Ground floor plan", &sample_stream());
    let source = Source::Bytes { name: "tb000151.NDW".into(), data: Arc::new(data) };
    let model = crate::loaders::load_with(&source, &Progress::default()).expect("Allplan");
    assert_eq!(model.format, "Allplan");
    let solid = model.layers.iter().find(|l| !l.hidden).unwrap();
    let auxiliary = model.layers.iter().find(|l| l.hidden).unwrap();
    assert_eq!(solid.triangle_count(), 32);
    assert_eq!(solid.elements.len(), 3);
    assert_eq!(auxiliary.triangle_count(), 12);
    assert_eq!(auxiliary.elements.len(), 1);
    let (lo, hi) = bounds(&solid.positions);
    assert!(close(lo, [0.0, 0.0, -0.3]) && close(hi, [11.0, 5.5, 5.0]), "{lo:?} {hi:?}");
    let (lo, hi) = bounds(&auxiliary.positions);
    assert!(close(lo, [2.0, 0.0, 0.0]) && close(hi, [3.0, 0.2, 2.0]), "{lo:?} {hi:?}");
    assert_eq!(model.props.len(), 4);
    assert!(model.props.values().all(|p| p.contains("Ground floor plan") && p.contains("0xC6")));
    let info = &model.project.info;
    assert!(info.contains(&("Allplan drawing file".into(), "Ground floor plan".into())));
    assert!(info.contains(&("Allplan pages".into(), "3".into())));
}

/// A kind 4 body from 1-based `vertices` (slot 0 added) and faces as loops of vertex numbers;
/// edges are shared between faces and walked reversed where needed.
fn explicit_body(vertices: &[[f64; 3]], faces: &[Vec<Vec<i32>>]) -> Vec<u8> {
    let mut edges: Vec<(i32, i32)> = Vec::new();
    let mut sizes = Vec::new();
    let mut entries = Vec::new();
    for face in faces {
        sizes.push(face.iter().map(Vec::len).sum::<usize>() as f64);
        for ring in face {
            for (i, &a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                let k = match edges.iter().position(|&e| e == (a, b) || e == (b, a)) {
                    Some(k) if edges[k] == (a, b) => k as f64 + 1.0,
                    Some(k) => -(k as f64 + 1.0),
                    None => {
                        edges.push((a, b));
                        edges.len() as f64
                    }
                };
                entries.push(k);
            }
        }
    }
    let mut topology = Vec::new();
    edges.iter().for_each(|(a, b)| topology.extend(a.to_le_bytes().into_iter().chain(b.to_le_bytes())));
    sizes.iter().chain(&entries).for_each(|v| topology.extend(v.to_le_bytes()));
    let all: Vec<[f64; 3]> = std::iter::once([0.0; 3]).chain(vertices.iter().copied()).collect();
    body(&Spec {
        flags1: 0,
        kind: 4,
        form: 0x0301,
        v: vertices.len() as i32,
        e: edges.len() as u32,
        f: faces.len() as u32,
        translate: [0.0; 3],
        vertices: &all,
        topology: &topology,
    })
}

/// Every triangle of a convex body faces away from its middle, as its stored normal does.
fn assert_outward(body: &Body) {
    let n = body.positions.len() as f64;
    let center: [f64; 3] = std::array::from_fn(|k| body.positions.iter().map(|p| p[k]).sum::<f64>() / n);
    for tri in body.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| body.positions[tri[k] as usize]);
        let n = cross(std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let out: [f64; 3] = std::array::from_fn(|k| a[k] - center[k]);
        assert!(dot(n, out) > 0.0, "inward triangle in body at 0x{:X}", body.offset);
        assert!(dot(n, body.normals[tri[0] as usize].map(f64::from)) > 0.0, "normal against winding");
    }
}

#[test]
fn bodies_face_outwards_by_signed_volume() {
    // A prism with a counter-clockwise bottom ring, one with a clockwise ring, and a kind 4
    // cube whose loops run clockwise seen from outside (both of the latter turn round).
    let mut s = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    let ring = [[0.0, 0.0], [0.0, 500.0], [500.0, 500.0], [500.0, 0.0]];
    let clockwise: Vec<[f64; 3]> =
        ring.iter().map(|p| [p[0], p[1], 0.0]).chain(ring.iter().map(|p| [p[0], p[1], 800.0])).collect();
    s.extend(body(&Spec { flags1: 0, kind: 0, form: 0x0301, v: -8, e: 12, f: 6, translate: [0.0; 3], vertices: &clockwise, topology: &[] }));
    let cube: Vec<[f64; 3]> = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]
        .iter()
        .map(|p: &[i32; 3]| p.map(|c| 4000.0 + 1000.0 * f64::from(c)))
        .collect();
    let inward = [[1, 2, 3, 4], [5, 8, 7, 6], [1, 5, 6, 2], [4, 3, 7, 8], [1, 4, 8, 5], [2, 6, 7, 3]];
    let faces: Vec<Vec<Vec<i32>>> = inward.iter().map(|f| vec![f.to_vec()]).collect();
    s.extend(explicit_body(&cube, &faces));
    let drawing = parse(&file(3, "Boxes", &s)).unwrap();
    assert_eq!(drawing.bodies.len(), 3);
    assert_eq!(drawing.bodies.iter().map(|b| b.indices.len() / 3).collect::<Vec<_>>(), [12, 12, 12]);
    drawing.bodies.iter().for_each(assert_outward);
}

/// A box prism of `kind` (0 or 1) from local (0, 0, 0) to (1000, 200, 3000), placed by the
/// 12-value matrix `m`.
fn placed_box(kind: u8, form: u16, m: [f64; 12]) -> Vec<u8> {
    let ring = [[0.0, 0.0], [1000.0, 0.0], [1000.0, 200.0], [0.0, 200.0]];
    let vertices: Vec<[f64; 3]> =
        ring.iter().map(|p| [p[0], p[1], 0.0]).chain(ring.iter().map(|p| [p[0], p[1], 3000.0])).collect();
    let mut r = body(&Spec { flags1: 0, kind, form, v: -8, e: 12, f: 6, translate: [0.0; 3], vertices: &vertices, topology: &[] });
    for (i, v) in m.iter().enumerate() {
        r[64 + 8 * i..72 + 8 * i].copy_from_slice(&v.to_le_bytes());
    }
    r
}

#[test]
fn reads_kind_0_prisms_and_column_major_matrices() {
    const IDENTITY: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    // Kind 0: no 8 constant bytes, so n8 = 48 instead of 49 (§7.4).
    let kind0 = placed_box(0, 0x0301, IDENTITY);
    assert_eq!(kind0.len(), 40 + 8 * 48);
    // 90° about z: x' = −y + tx, y' = x + ty (§7.4).
    let turned = placed_box(1, 0x0301, [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5000.0, 0.0, 100.0]);
    // Kind 0 with another form (not 0x0301, 0x0101 or 0x0201) is not known yet: skipped.
    let unknown = placed_box(0, 0x0401, IDENTITY);
    let mut s = kind0.clone();
    s.extend(&turned);
    s.extend(&unknown);
    let drawing = parse(&file(3, "Kind 0", &s)).unwrap();
    assert_eq!(drawing.bodies.len(), 2);
    assert_eq!(drawing.skipped_unreadable, 1);
    let extent = |body: &Body| {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &body.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    };
    let (first, second) = (&drawing.bodies[0], &drawing.bodies[1]);
    assert_eq!((first.kind, first.indices.len() / 3), (0, 12));
    assert_eq!(extent(first), ([0.0, 0.0, 0.0], [1000.0, 200.0, 3000.0]));
    assert_eq!(extent(second), ([4800.0, 0.0, 100.0], [5000.0, 1000.0, 3100.0]));
    assert_outward(first);
    assert_outward(second);
}

#[test]
fn a_header_with_low_bits_in_byte_0_is_invalid() {
    // A body whose byte 0 has low bits set is no record: the reader resyncs past it.
    let a = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    let mut bad = prism(0, 0x0301, [2000.0, 0.0, 0.0], [3000.0, 200.0, 3000.0]);
    bad[0] = 0x7B;
    let c = prism(0, 0x0301, [4000.0, 0.0, 0.0], [5000.0, 200.0, 3000.0]);
    let mut s = a.clone();
    s.extend(&bad);
    s.extend(&c);
    let drawing = parse(&file(3, "Low bits", &s)).unwrap();
    let offsets: Vec<usize> = drawing.bodies.iter().map(|b| b.offset).collect();
    assert_eq!(offsets, [STREAM_START, STREAM_START + a.len() + bad.len()]);
}

#[test]
fn plate_hole_is_left_open() {
    let drawing = parse(&file(3, "Plate", &plate_with_hole([0.0; 3]))).unwrap();
    let body = &drawing.bodies[0];
    let mut area = 0.0;
    for tri in body.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| body.positions[tri[k] as usize]);
        area += ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
    }
    assert!((area - 750_000.0).abs() < 1e-6, "area {area}");
    assert!(body.positions.iter().all(|p| p[0] < 1e6), "slot 0 used");
}

#[test]
fn empty_drawing_file_has_no_bodies() {
    let data = file(2, "QUICKSTART", &[]);
    assert_eq!(data.len(), 12 + 2 * PAGE + 64);
    let drawing = parse(&data).unwrap();
    assert_eq!((drawing.name.as_str(), drawing.pages, drawing.bodies.len()), ("QUICKSTART", 2, 0));
    let error = build(&drawing, None).err().unwrap();
    assert!(error.contains("no 3D bodies"), "{error}");
}

#[test]
fn rejects_other_files() {
    assert!(parse(b"").is_err());
    assert!(parse(b"solid cube\nendsolid\n").unwrap_err().contains("not an Allplan"));
    let mut layout = file(3, "Layout", &[]);
    layout[2] = 0;
    assert!(parse(&layout).unwrap_err().contains("layout"));
}

#[test]
fn truncated_or_garbage_input_does_not_panic() {
    let data = file(3, "Ground floor plan", &sample_stream());
    let stream_end = 12 + 2 * PAGE + sample_stream().len();
    for cut in (0..64).chain((NAME_OFFSET..NAME_OFFSET + 150).step_by(7)).chain((12 + 2 * PAGE - 8..stream_end + 8).step_by(3)) {
        let _ = parse(&data[..cut.min(data.len())]);
    }
    // A garbage tail right up to T, and pseudo-random bytes across the whole stream.
    let mut tail = data.clone();
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for b in &mut tail[stream_end..12 + 3 * PAGE] {
        *b = next() as u8;
    }
    // The body found by resynchronisation is lost (no valid record follows it); the rest stays.
    let drawing = parse(&tail).unwrap();
    assert!(drawing.bodies.len() >= 3);
    for round in 0..200 {
        let mut fuzz = data.clone();
        for _ in 0..(1 + round % 40) {
            let at = 12 + 2 * PAGE + (next() as usize) % (stream_end - 12 - 2 * PAGE);
            fuzz[at] = next() as u8;
        }
        let _ = parse(&fuzz).map(|d| build(&d, None));
    }
    // A header whose page count points far beyond the end of the file.
    let mut long = data[..12 + 2 * PAGE + 200].to_vec();
    long[8..10].copy_from_slice(&0xFFFEu16.to_le_bytes());
    let _ = parse(&long);
}

#[test]
fn resync_past_many_headers_into_one_long_padding_run_is_fast() {
    // About 10 MB: garbage that forces a resync, then 100 000 strictly valid headers whose
    // records all end at the start of one long run of padding followed by garbage, so no
    // candidate is valid; near the end a real body that the resync must still find.
    let pages = 320u16;
    let mut data = file(pages, "Crafted", &[]);
    let end = 12 + usize::from(pages) * PAGE;
    let headers = 100_000;
    let region = STREAM_START + 8 + HEADER * headers;
    data[STREAM_START..STREAM_START + 8].fill(0xFF);
    for i in 0..headers {
        let q = STREAM_START + 8 + HEADER * i;
        let n8 = ((region - q - HEADER) / 8) as u32;
        data[q..q + HEADER].copy_from_slice(&header(0x82, 0, 0, n8));
    }
    let boxed = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    let body_at = end - 4096;
    data[body_at - 64..body_at].fill(0xFF);
    data[body_at..body_at + boxed.len()].copy_from_slice(&boxed);
    let started = web_time::Instant::now();
    let drawing = parse(&data).unwrap();
    let elapsed = started.elapsed();
    eprintln!("crafted 10 MB file parsed in {elapsed:?}");
    assert!(elapsed < std::time::Duration::from_secs(2), "took {elapsed:?}");
    assert_eq!(drawing.bodies.len(), 1);
    assert_eq!(drawing.bodies[0].offset, body_at);
}

/// Sets the key (u32@24, u16@12) of a record (§8).
fn keyed(mut record: Vec<u8>, key: Key) -> Vec<u8> {
    record[24..28].copy_from_slice(&key.0.to_le_bytes());
    record[12..14].copy_from_slice(&key.1.to_le_bytes());
    record
}

/// An element record (§7.3): a rectangular outline (n16 = 4) and `n8` blocks of 8 bytes
/// (36 for the full record of 392 bytes), so q = 104.
fn element(key: Key, marker: bool, name: &str, quantities: [f64; 5], type_code: Option<(u8, u8)>, n8: u32) -> Vec<u8> {
    let mut r = header(0xEF, 0, 4, n8);
    for (x, y) in [(0.0f64, 0.0f64), (1000.0, 0.0), (1000.0, 200.0), (0.0, 200.0)] {
        r.extend(x.to_le_bytes());
        r.extend(y.to_le_bytes());
    }
    r.resize(HEADER + 64 + 8 * n8 as usize, 0);
    let q = HEADER + 64;
    if marker {
        r[q + 8..q + 12].copy_from_slice(b"||||");
    }
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.resize(36, 0x20);
    for (i, u) in units.iter().enumerate() {
        r[q + 32 + 2 * i..q + 34 + 2 * i].copy_from_slice(&u.to_le_bytes());
    }
    for (i, v) in quantities.iter().enumerate() {
        r[q + 104 + 8 * i..q + 112 + 8 * i].copy_from_slice(&v.to_le_bytes());
    }
    if let Some((group, subtype)) = type_code.filter(|_| q + 284 <= r.len()) {
        r[q + 280] = 0x81;
        r[q + 282] = group;
        r[q + 283] = subtype;
    }
    keyed(r, key)
}

fn props_of(loaded: &Loaded, offset: usize) -> serde_json::Value {
    let text = loaded.layers.iter().flat_map(|l| &l.props).find(|(id, _)| *id == offset as u64).map(|(_, p)| p).unwrap();
    serde_json::from_str(text).unwrap()
}

#[test]
fn links_bodies_to_element_records() {
    let q = [2.75, 0.24, 9.0, 2.16, 5.94];
    let at = |i: f64| prism(0, 0x0301, [1000.0 * i, 0.0, 0.0], [1000.0 * i + 500.0, 200.0, 3000.0]);
    let mut s = Vec::new();
    let mut offsets = Vec::new();
    let mut push = |s: &mut Vec<u8>, record: Vec<u8>, is_body: bool| {
        if is_body {
            offsets.push(STREAM_START + s.len());
        }
        s.extend(record);
    };
    // 0: element before its body; the name is a catalogue code.
    push(&mut s, element((1, 1), true, "WA-RFC\\", q, Some((0x01, 0x01)), 36), false);
    push(&mut s, keyed(at(0.0), (1, 1)), true);
    // 1: body in a container, element after it.
    push(&mut s, header(0x64, 0, 0, 54), false);
    push(&mut s, keyed(at(1.0), (2, 1)), true);
    push(&mut s, element((2, 1), true, "Floor", [0.3; 5], Some((0x01, 0x04)), 36), false);
    // 2: two element records with one key: the first wins.
    push(&mut s, keyed(at(2.0), (3, 1)), true);
    push(&mut s, element((3, 1), true, "First", [0.1; 5], Some((0x01, 0x47)), 36), false);
    push(&mut s, element((3, 1), true, "Second", [0.2; 5], Some((0x01, 0x01)), 36), false);
    // 3: element without '||||': not linked.
    push(&mut s, keyed(at(3.0), (4, 1)), true);
    push(&mut s, element((4, 1), false, "No data", [0.4; 5], Some((0x01, 0x01)), 36), false);
    // 4: element too short for the type (q + 284 past the end): name and quantities only.
    push(&mut s, keyed(at(4.0), (5, 1)), true);
    push(&mut s, element((5, 1), true, "Short", [0.5; 5], Some((0x01, 0x01)), 18), false);
    // 5: no element with this key.
    push(&mut s, keyed(at(5.0), (6, 1)), true);
    // 6: auxiliary window opening.
    push(&mut s, keyed(prism(1, 0x0301, [6000.0, 0.0, 900.0], [6500.0, 200.0, 2100.0]), (7, 1)), true);
    push(&mut s, element((7, 1), true, "Window", [1.2; 5], Some((0x59, 0x17)), 36), false);
    // 7: a type code not in the table.
    push(&mut s, keyed(at(7.0), (8, 1)), true);
    push(&mut s, element((8, 1), true, "", [0.0; 5], Some((0x77, 0x01)), 36), false);
    // 8: same u32 as element 0 but another u16: not linked.
    push(&mut s, keyed(at(8.0), (1, 2)), true);
    // 9: a first record without data does not count; a later one with data does (§8.1).
    push(&mut s, element((9, 1), false, "No data", [0.9; 5], Some((0x01, 0x01)), 36), false);
    push(&mut s, keyed(at(9.0), (9, 1)), true);
    push(&mut s, element((9, 1), true, "Later", [0.6; 5], Some((0x01, 0x06)), 36), false);
    // 10: u32@24 = 0 is no key: neither the element record nor the body takes part (§8.1).
    push(&mut s, element((0, 5), true, "No key", [0.7; 5], Some((0x01, 0x01)), 36), false);
    push(&mut s, keyed(at(10.0), (0, 5)), true);

    let drawing = parse(&file(3, "Elements", &s)).unwrap();
    assert_eq!(drawing.bodies.iter().map(|b| b.offset).collect::<Vec<_>>(), offsets);
    let element_of = |i: usize| drawing.bodies[i].element.map(|e| &drawing.elements[e]);
    let linked: Vec<bool> = (0..11).map(|i| element_of(i).is_some()).collect();
    assert_eq!(linked, [true, true, true, false, true, false, true, true, false, true, false]);
    assert_eq!(element_of(9).unwrap().name, "Later");
    assert!(drawing.elements.iter().all(|e| e.name != "No key"));
    let wall = element_of(0).unwrap();
    assert_eq!((wall.name.as_str(), wall.quantities, wall.type_code), ("WA-RFC", q, Some((0x01, 0x01))));
    assert_eq!(element_of(2).unwrap().name, "First");
    let short = element_of(4).unwrap();
    assert_eq!((short.name.as_str(), short.quantities, short.type_code), ("Short", [0.5; 5], None));

    let loaded = build(&drawing, None).unwrap();
    let layers: Vec<(&str, usize, bool)> =
        loaded.layers.iter().map(|l| (l.name.as_str(), l.elements.len(), l.hidden)).collect();
    assert_eq!(
        layers,
        [
            ("Walls", 1, false),
            ("Slabs", 1, false),
            ("Beams", 1, false),
            ("Stairs", 1, false),
            ("Other", 6, false),
            ("Auxiliary bodies (openings, rooms)", 1, true)
        ]
    );
    let colors: std::collections::HashSet<String> = loaded.layers.iter().map(|l| format!("{:?}", l.color)).collect();
    assert_eq!(colors.len(), loaded.layers.len());

    let wall = props_of(&loaded, offsets[0]);
    assert_eq!(wall["Name"], "WA-RFC");
    assert_eq!(wall["Element type"], "Wall");
    assert_eq!(wall["Type code"], "01 01");
    assert_eq!(wall["Height (m)"], 2.75);
    assert_eq!(wall["Volume (m³)"], 5.94);
    let short = props_of(&loaded, offsets[4]);
    assert_eq!(short["Name"], "Short");
    assert!(short.get("Element type").is_none() && short.get("Type code").is_none());
    assert_eq!(props_of(&loaded, offsets[6])["Element type"], "Window opening");
    let unknown = props_of(&loaded, offsets[7]);
    assert_eq!(unknown["Element type"], "Element 77 01");
    assert!(unknown.get("Name").is_none());
    let loose = props_of(&loaded, offsets[5]);
    assert!(loose.get("Name").is_none() && loose.get("Height (m)").is_none());
    assert!(loaded.project.info.contains(&("Allplan bodies linked to an element".into(), "7".into())));
}

#[test]
fn resync_keeps_a_body_followed_by_padding_to_the_end() {
    // Garbage forces a resync onto the body; after it run more than three pages of padding.
    let mut s = vec![0xFFu8; 8];
    s.extend(prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]));
    let mut data = file(5, "Last body", &s);
    assert_eq!(parse(&data).unwrap().bodies.len(), 1);
    // The same padding followed by data is longer than a page: the candidate is not valid.
    data[12 + 5 * PAGE - 64..12 + 5 * PAGE].fill(0xFF);
    assert_eq!(parse(&data).unwrap().bodies.len(), 0);
}

/// A kind-0 open surface (form 0x0201) of one triangle: |V| = 3 vertices and edges indexing
/// them from 1 (§9.3).
fn open_triangle(flags1: u8, corners: [[f64; 3]; 3]) -> Vec<u8> {
    let mut topology = Vec::new();
    for (a, b) in [(1i32, 2i32), (2, 3), (3, 1)] {
        topology.extend(a.to_le_bytes());
        topology.extend(b.to_le_bytes());
    }
    for v in [3.0f64, 1.0, 2.0, 3.0] {
        topology.extend(v.to_le_bytes());
    }
    body(&Spec { flags1, kind: 0, form: FORM_OPEN, v: 3, e: 3, f: 1, translate: [0.0; 3], vertices: &corners, topology: &topology })
}

/// A representation (0x50): 3D (byte 81 = 1) or 2D (byte 80 = 1), nested records from 216.
fn representation(three_d: bool, nested: &[u8]) -> Vec<u8> {
    let len = REPRESENTATION_BODY + nested.len();
    let mut r = header(0x50, 0, 0, ((len - HEADER) / 8) as u32);
    r.resize(REPRESENTATION_BODY, 0);
    r[80] = u8::from(!three_d);
    r[81] = u8::from(three_d);
    r.extend_from_slice(nested);
    r
}

fn utf16_into(r: &mut [u8], at: usize, text: &str, units: usize) {
    let mut all: Vec<u16> = text.encode_utf16().collect();
    all.resize(units, 0x20);
    for (i, u) in all.iter().enumerate() {
        r[at + 2 * i..at + 2 * i + 2].copy_from_slice(&u.to_le_bytes());
    }
}

/// A macro definition (0x5A): number, name and representations from offset 376 (§9.1).
fn definition(number: u32, name: &str, representations: &[Vec<u8>]) -> Vec<u8> {
    let start = 376;
    let len = start + representations.iter().map(Vec::len).sum::<usize>();
    let mut d = header(0x5A, 0, 0, ((len - HEADER) / 8) as u32);
    d.resize(start, 0);
    d[28..32].copy_from_slice(&number.to_le_bytes());
    d[48..52].copy_from_slice(b"||||");
    utf16_into(&mut d, 72, name, 32);
    representations.iter().for_each(|r| d.extend_from_slice(r));
    d
}

/// A macro placement (0xEB) with a four-point outline, a name and a matrix at [len − 104,
/// len − 8) (§9.2).
fn placement(number: u32, name: &str, m: [f64; 12]) -> Vec<u8> {
    let mut r = header(0xEB, 0, 4, 24);
    r.resize(296, 0);
    r[28..32].copy_from_slice(&number.to_le_bytes());
    let q = HEADER + 64;
    r[q + 8..q + 12].copy_from_slice(b"||||");
    utf16_into(&mut r, q + 16, name, 32);
    for (i, v) in m.iter().enumerate() {
        r[192 + 8 * i..200 + 8 * i].copy_from_slice(&v.to_le_bytes());
    }
    r
}

/// Every triangle of a convex mesh faces away from its middle, as its stored normal does.
fn assert_outward_mesh(positions: &[[f64; 3]], normals: &[[f32; 3]], indices: &[u32]) {
    let n = positions.len() as f64;
    let center: [f64; 3] = std::array::from_fn(|k| positions.iter().map(|p| p[k]).sum::<f64>() / n);
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| positions[tri[k] as usize]);
        let n = cross(std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        assert!(dot(n, std::array::from_fn(|k| a[k] - center[k])) > 0.0, "inward triangle");
        assert!(dot(n, normals[tri[0] as usize].map(f64::from)) > 0.0, "normal against winding");
    }
}

const MOVE: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 10000.0, 0.0, 0.0];
const TURN: [f64; 12] = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5000.0, 0.0];
const MIRROR: [f64; 12] = [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 20000.0, 0.0, 0.0];

/// The macro stream of §7.5 plus the other cases; returns it with the placement offsets.
fn macro_stream() -> (Vec<u8>, Vec<usize>) {
    let boxed = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    let triangle = open_triangle(0, [[0.0, 0.0, 3000.0], [1000.0, 0.0, 3000.0], [0.0, 200.0, 3000.0]]);
    let opening = prism(1, 0x0301, [100.0, 0.0, 100.0], [900.0, 200.0, 900.0]);
    let mut three_d = boxed.clone();
    three_d.extend(&triangle);
    three_d.extend(&opening);
    let flat = prism(0, 0x0301, [0.0; 3], [5e5, 5e5, 1.0]);
    let chair = definition(7, "Stuhl", &[representation(false, &flat), representation(true, &three_d)]);
    let second = definition(7, "Second", &[representation(true, &flat)]);
    let plan_only = definition(8, "Nur 2D", &[representation(false, &flat)]);
    let mut short = header(0xEB, 0, 0, 3);
    short.resize(HEADER + 24, 0);
    short[28..32].copy_from_slice(&7u32.to_le_bytes());

    let mut s = Vec::new();
    let mut placements = Vec::new();
    let mut put = |s: &mut Vec<u8>, record: Vec<u8>, is_placement: bool| {
        if is_placement {
            placements.push(STREAM_START + s.len());
        }
        s.extend(record);
    };
    // 0: placed before its definition.
    put(&mut s, placement(7, "Chair", MOVE), true);
    put(&mut s, chair, false);
    // 1: no name of its own: the macro's name.
    put(&mut s, placement(7, "", TURN), true);
    // 2: mirrored.
    put(&mut s, placement(7, "Mirrored chair", MIRROR), true);
    // 3: an unknown macro, 4: a macro without 3D, 5: a catalogue name, 6: too short.
    put(&mut s, placement(99, "Ghost", MOVE), true);
    put(&mut s, plan_only, false);
    put(&mut s, placement(8, "Plan", MOVE), true);
    put(&mut s, placement(7, "ID-WD\\", MOVE), true);
    put(&mut s, short, true);
    // A later definition with the same number does not count.
    put(&mut s, second, false);
    // An open surface in the drawing itself, its loop running so that a closed body would
    // turn round.
    put(&mut s, open_triangle(0, [[0.0, 0.0, 0.0], [1000.0, 0.0, 1000.0], [1000.0, 1000.0, 0.0]]), false);
    (s, placements)
}

#[test]
fn places_macros() {
    let (s, offsets) = macro_stream();
    let data = file(3, "Macros", &s);
    let drawing = parse(&data).unwrap();
    let placed: Vec<Placed> = drawing.placements.iter().map(|p| p.placed).collect();
    assert_eq!(
        placed,
        [
            Placed::Resolved(0),
            Placed::Resolved(0),
            Placed::Resolved(0),
            Placed::UnknownMacro,
            Placed::Without3d,
            Placed::Resolved(0),
            Placed::Unreadable
        ]
    );
    assert_eq!(drawing.placements.iter().map(|p| p.offset).collect::<Vec<_>>(), offsets);
    // One definition read: the 2D representation and the later duplicate are left out.
    assert_eq!(drawing.macros.len(), 1);
    let chair = &drawing.macros[0];
    assert_eq!((chair.number, chair.name.as_str(), chair.bodies.len()), (7, "Stuhl", 3));
    let kinds: Vec<(u8, bool, bool, usize)> =
        chair.bodies.iter().map(|b| (b.kind, b.open, b.auxiliary, b.indices.len() / 3)).collect();
    assert_eq!(kinds, [(1, false, false, 12), (0, true, false, 1), (1, false, true, 12)]);

    // The open surface in the drawing keeps the direction of its loop.
    assert_eq!(drawing.bodies.len(), 1);
    let surface = &drawing.bodies[0];
    assert!(surface.open);
    let third = 1.0 / 3f32.sqrt();
    assert!(surface.normals.iter().all(|n| (n[0] + third).abs() < 1e-5 && (n[1] - third).abs() < 1e-5 && (n[2] - third).abs() < 1e-5));

    // Placed: moved, turned 90° about z, mirrored (still facing outwards).
    let extent = |m: &[f64; 12]| {
        let (positions, normals, indices) = place(&chair.bodies[0], m);
        assert_outward_mesh(&positions, &normals, &indices);
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    };
    assert_eq!(extent(&MOVE), ([10000.0, 0.0, 0.0], [11000.0, 200.0, 3000.0]));
    assert_eq!(extent(&TURN), ([-200.0, 5000.0, 0.0], [0.0, 6000.0, 3000.0]));
    assert_eq!(extent(&MIRROR), ([19000.0, 0.0, 0.0], [20000.0, 200.0, 3000.0]));

    let loaded = build(&drawing, None).unwrap();
    let layers: Vec<(&str, usize, usize, bool)> =
        loaded.layers.iter().map(|l| (l.name.as_str(), l.elements.len(), l.triangle_count(), l.hidden)).collect();
    assert_eq!(
        layers,
        [("Other", 1, 1, false), ("Macros", 4, 4 * 13, false), ("Auxiliary bodies (openings, rooms)", 4, 4 * 12, true)]
    );
    let macros = &loaded.layers[1];
    let ids: Vec<u64> = macros.elements.iter().map(|e| e.0).collect();
    assert_eq!(ids, [offsets[0], offsets[1], offsets[2], offsets[5]].map(|o| o as u64));
    let first = props_of(&loaded, offsets[0]);
    assert_eq!((first["Name"].as_str(), first["Macro"].as_str()), (Some("Chair"), Some("Stuhl")));
    assert_eq!((first["Macro number"].as_u64(), first["Bodies"].as_u64()), (Some(7), Some(3)));
    assert_eq!(props_of(&loaded, offsets[1])["Name"], "Stuhl");
    assert_eq!(props_of(&loaded, offsets[5])["Name"], "ID-WD");
    let summary = loaded.project.info.iter().find(|(k, _)| k == "Allplan macro placements").map(|(_, v)| v.as_str());
    assert_eq!(summary, Some("7 (shown 4, without 3D 1, unknown macro 1, unreadable 1, over the triangle limit 0)"));
}

#[test]
fn a_large_macro_is_read_once_and_placed_quickly() {
    // tb000152 places 3268 macro bodies with 25 placements; ten times that: one macro of 1320
    // boxes, placed 25 times (33 000 bodies).
    let mut nested = Vec::new();
    for i in 0..1320 {
        let x = f64::from(i % 60) * 100.0;
        let y = f64::from(i / 60) * 100.0;
        nested.extend(prism(0, 0x0301, [x, y, 0.0], [x + 50.0, y + 50.0, 400.0]));
    }
    let mut s = definition(42, "Shelf", &[representation(true, &nested)]);
    for i in 0..25 {
        let mut m = MOVE;
        m[9] = 10000.0 * f64::from(i);
        s.extend(placement(42, "Shelf", m));
    }
    let pages = u16::try_from(s.len() / PAGE + 3).unwrap();
    let data = file(pages, "Large macro", &s);
    let started = web_time::Instant::now();
    let drawing = parse(&data).unwrap();
    let parsed = started.elapsed();
    let loaded = build(&drawing, None).unwrap();
    let elapsed = started.elapsed();
    eprintln!("1320 macro bodies placed 25 times in {elapsed:?} (read {parsed:?})");
    assert!(drawing.bodies.is_empty());
    assert_eq!(drawing.macros.len(), 1);
    assert_eq!(drawing.macros[0].bodies.len(), 1320);
    let macros = loaded.layers.iter().find(|l| l.name == "Macros").unwrap();
    assert_eq!((macros.elements.len(), macros.triangle_count()), (25, 25 * 1320 * 12));
    assert!(elapsed < std::time::Duration::from_secs(5), "took {elapsed:?}");
}

#[test]
fn macro_records_with_low_bits_in_byte_0_are_read() {
    // Inside a macro, byte 0 of a header is not checked (§9.1): nested records mostly have
    // 0x7A or 0x7E there, and some representations too.
    let mut boxed = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    boxed[0] = 0x7A;
    let mut container = header(0x64, 0, 0, (boxed.len() / 8) as u32);
    container[0] = 0x7E;
    let mut triangle = open_triangle(0, [[0.0, 0.0, 0.0], [500.0, 0.0, 0.0], [0.0, 500.0, 0.0]]);
    triangle[0] = 0x7E;
    let mut nested = container;
    nested.extend(&boxed);
    nested.extend(&triangle);
    let mut three_d = representation(true, &nested);
    three_d[0] = 0x7E;
    let mut s = definition(5, "Cupboard", &[three_d]);
    s.extend(placement(5, "Hall cupboard", MOVE));
    let drawing = parse(&file(3, "Low bits in macros", &s)).unwrap();
    assert_eq!(drawing.placements[0].placed, Placed::Resolved(0));
    let bodies: Vec<(u8, usize)> = drawing.macros[0].bodies.iter().map(|b| (b.kind, b.indices.len() / 3)).collect();
    assert_eq!(bodies, [(1, 12), (0, 1)]);
    // In the drawing's own stream the rule stays: such a body is no record there.
    assert!(drawing.bodies.is_empty());
    let mut alone = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
    alone[0] = 0x7A;
    assert!(parse(&file(3, "Low bits", &alone)).unwrap().bodies.is_empty());
}

#[test]
fn broken_macros_do_not_panic() {
    let (s, _) = macro_stream();
    let data = file(3, "Macros", &s);
    let end = STREAM_START + s.len();
    for cut in (STREAM_START..end + 8).step_by(5) {
        let _ = parse(&data[..cut]).map(|d| build(&d, None));
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..300 {
        let mut fuzz = data.clone();
        for _ in 0..(1 + round % 30) {
            let at = STREAM_START + (next() as usize) % (end - STREAM_START);
            fuzz[at] = next() as u8;
        }
        let _ = parse(&fuzz).map(|d| build(&d, None));
    }
}

/// Appends a tail to a body record (padded to 8 bytes, length updated) and sets its colour
/// number (u16@20).
fn with_tail(mut record: Vec<u8>, tail: &[u8], color_number: u16) -> Vec<u8> {
    let mut tail = tail.to_vec();
    tail.resize(tail.len().div_ceil(8) * 8, 0);
    let n8 = (u32::from(record[17]) << 16 | u32::from(u16::from_le_bytes([record[18], record[19]]))) + (tail.len() / 8) as u32;
    record[17] = (n8 >> 16) as u8;
    record[18..20].copy_from_slice(&(n8 as u16).to_le_bytes());
    record[20..22].copy_from_slice(&color_number.to_le_bytes());
    record.extend(tail);
    record
}

/// A body tail with a surface name at +16, after 8 zero bytes and the double 1.0 (§10.1).
fn surface_tail(name: &str) -> Vec<u8> {
    let mut tail = vec![0u8; 8];
    tail.extend(1.0f64.to_le_bytes());
    tail.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    tail.extend([0, 0]);
    tail
}

/// An 8-bit palette preview: width, height, pixels (palette indices) and 256 RGB entries.
struct Preview {
    w: u16,
    h: u16,
    pixels: Vec<u8>,
    palette: Vec<[u8; 3]>,
    compression: u16,
}

/// A TIFF entry: tag, type, count and value bytes.
type Entry = (u16, u16, u32, Vec<u8>);

/// A little-endian TIFF: `pixels` at offset 8, then the values that do not fit in their entry,
/// then the IFD.
fn tiff_file(pixels: &[u8], entries: &[Entry]) -> Vec<u8> {
    let mut data = b"II*\0\0\0\0\0".to_vec();
    data.extend_from_slice(pixels);
    let mut fields = Vec::new();
    for (tag, kind, count, bytes) in entries {
        let value = if bytes.len() <= 4 {
            let mut v = bytes.clone();
            v.resize(4, 0);
            v
        } else {
            if data.len() % 2 == 1 {
                data.push(0);
            }
            let at = data.len() as u32;
            data.extend_from_slice(bytes);
            at.to_le_bytes().to_vec()
        };
        fields.push((*tag, *kind, *count, value));
    }
    if data.len() % 2 == 1 {
        data.push(0);
    }
    let ifd = data.len() as u32;
    data[4..8].copy_from_slice(&ifd.to_le_bytes());
    data.extend((fields.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in fields {
        data.extend(tag.to_le_bytes());
        data.extend(kind.to_le_bytes());
        data.extend(count.to_le_bytes());
        data.extend(value);
    }
    data.extend([0; 4]);
    data
}

fn palette_entry(palette: &[[u8; 3]]) -> Entry {
    let map: Vec<u8> = (0..3).flat_map(|k| palette.iter().map(move |c| u16::from(c[k]) << 8)).flat_map(u16::to_le_bytes).collect();
    (320, 3, 768, map)
}

/// A `.surf`: a little-endian TIFF with tag 65001 (RGB), optionally tag 65019 (texture) and a
/// palette preview (§10.2).
fn surf(rgb: [u8; 3], texture: Option<&str>, preview: Option<&Preview>) -> Vec<u8> {
    let mut entries: Vec<Entry> = vec![(65001, 1, 3, rgb.to_vec())];
    if let Some(texture) = texture {
        let bytes: Vec<u8> = texture.encode_utf16().flat_map(u16::to_le_bytes).collect();
        entries.push((65019, 1, bytes.len() as u32, bytes));
    }
    let Some(p) = preview else { return tiff_file(&[], &entries) };
    let short = |v: u16| v.to_le_bytes().to_vec();
    entries.extend([
        (256, 3, 1, short(p.w)),
        (257, 3, 1, short(p.h)),
        (258, 3, 1, short(8)),
        (259, 3, 1, short(p.compression)),
        (262, 3, 1, short(3)),
        (273, 4, 1, 8u32.to_le_bytes().to_vec()),
        (277, 3, 1, short(1)),
        (278, 3, 1, short(p.h)),
        (279, 4, 1, (p.pixels.len() as u32).to_le_bytes().to_vec()),
        palette_entry(&p.palette),
    ]);
    tiff_file(&p.pixels, &entries)
}

/// An `animation.cfg`: version field, then per entry the name length, `*N`, a gap of 2 or 4
/// bytes, the u32 N and R, G, B (§10.3).
fn cfg(version: u16, gap: usize, entries: &[(u32, [u8; 3])]) -> Vec<u8> {
    let mut data = vec![0x01, 0x00];
    data.extend(version.to_le_bytes());
    data.extend([0x11; 6]);
    for (n, rgb) in entries {
        let name: Vec<u8> = format!("*{n}").encode_utf16().flat_map(u16::to_le_bytes).collect();
        data.extend((name.len() as u16).to_le_bytes());
        data.extend(&name);
        data.extend(vec![0u8; gap]);
        data.extend(n.to_le_bytes());
        data.extend(rgb);
        data.extend([0x40, 0x00, 0x00]);
    }
    data
}

/// Project files in memory, found case-insensitively.
struct Memory(HashMap<String, Vec<u8>>);

impl Memory {
    fn new(files: &[(&str, Vec<u8>)]) -> Self {
        Self(files.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect())
    }
}

impl ProjectFiles for Memory {
    fn read(&mut self, path: &[&str]) -> Option<Vec<u8>> {
        self.0.get(&path.join("/").to_lowercase()).cloned()
    }
}

fn middle_preview(compression: u16) -> Preview {
    // White around, the middle square (columns and rows 3..=4 of 8) red, green, blue and grey.
    let mut pixels = vec![0u8; 64];
    for (i, at) in [3 * 8 + 3, 3 * 8 + 4, 4 * 8 + 3, 4 * 8 + 4].into_iter().enumerate() {
        pixels[at] = i as u8 + 1;
    }
    let mut palette = vec![[255, 255, 255]; 256];
    palette[1] = [100, 0, 0];
    palette[2] = [0, 100, 0];
    palette[3] = [0, 0, 100];
    palette[4] = [100, 100, 100];
    Preview { w: 8, h: 8, pixels, palette, compression }
}

#[test]
fn reads_colour_tables_of_both_layouts() {
    let entries = [(0, [0, 0, 0]), (1, [255, 255, 255]), (21, [73, 73, 73]), (255, [1, 2, 3])];
    let want: HashMap<u16, [u8; 3]> = entries.iter().map(|&(n, c)| (n as u16, c)).collect();
    assert_eq!(color_table(&cfg(2, 2, &entries)), want);
    assert_eq!(color_table(&cfg(3, 4, &entries)), want);
    // The layout decides, not the version field (a 2025 project: 0x0103 with the +4 layout).
    assert_eq!(color_table(&cfg(0x0103, 4, &entries)), want);
    assert!(color_table(b"").is_empty() && color_table(b"*\0").is_empty());
}

#[test]
fn reads_surface_colours() {
    assert_eq!(surface_color(&surf([10, 20, 30], None, None)), Some(([10, 20, 30], false)));
    assert_eq!(surface_color(&surf([10, 20, 30], Some(""), None)), Some(([10, 20, 30], false)));
    // With a texture: the mean of the middle square of the preview.
    let textured = surf([200, 200, 200], Some("FFC\\PARKETT\\FFC-Parkett.jpg"), Some(&middle_preview(1)));
    assert_eq!(surface_color(&textured), Some(([50, 50, 50], true)));
    // A preview kind not supported (compressed): the tint of 65001.
    let packed = surf([200, 200, 200], Some("x.jpg"), Some(&middle_preview(5)));
    assert_eq!(surface_color(&packed), Some(([200, 200, 200], true)));
    assert_eq!(surface_color(b"MM\0*"), None);
}

/// A crafted textured `.surf`: a `side` × `side` preview, one row per strip, every strip at
/// the same 4096 bytes of palette index 1 (§10.2 review).
fn shared_strips(side: u32) -> Vec<u8> {
    let long = |v: u32| v.to_le_bytes().to_vec();
    let short = |v: u16| v.to_le_bytes().to_vec();
    let strips: Vec<u8> = (0..side).flat_map(|_| 8u32.to_le_bytes()).collect();
    let counts: Vec<u8> = (0..side).flat_map(|_| 4096u32.to_le_bytes()).collect();
    let mut palette = vec![[255, 255, 255]; 256];
    palette[1] = [12, 34, 56];
    let texture: Vec<u8> = "x.jpg".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let entries: Vec<Entry> = vec![
        (65001, 1, 3, vec![200, 200, 200]),
        (65019, 1, texture.len() as u32, texture),
        (256, 4, 1, long(side)),
        (257, 4, 1, long(side)),
        (258, 3, 1, short(8)),
        (259, 3, 1, short(1)),
        (262, 3, 1, short(3)),
        (273, 4, side, strips),
        (277, 3, 1, short(1)),
        (278, 3, 1, short(1)),
        (279, 4, side, counts),
        palette_entry(&palette),
    ];
    tiff_file(&[1u8; 4096], &entries)
}

#[test]
fn a_huge_preview_is_bounded() {
    let started = web_time::Instant::now();
    // Above 4096 a side: the tint of 65001, without reading the preview.
    assert_eq!(surface_color(&shared_strips(65536)), Some(([200, 200, 200], true)));
    // 4096 a side, every read succeeding: at most 256 × 256 pixels are read.
    assert_eq!(surface_color(&shared_strips(4096)), Some(([12, 34, 56], true)));
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(2), "took {elapsed:?}");
}

#[test]
fn finds_the_surface_name_in_a_body_tail() {
    assert_eq!(surface_name(&surface_tail("FFC\\ANSTRICH\\FFC-Anstrich-weiss.surf")).as_deref(), Some("FFC\\ANSTRICH\\FFC-Anstrich-weiss.surf"));
    assert_eq!(surface_name(&surface_tail("Glas.SURF")).as_deref(), Some("Glas.SURF"));
    assert_eq!(surface_name(&surface_tail("Material name")), None);
    // Text that is not followed by NUL does not count.
    let mut open = surface_tail("a.surf");
    open.truncate(open.len() - 2);
    open.extend("xy".encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(surface_name(&open), None);
    assert_eq!(surface_path("..\\design.surf"), None);
    assert_eq!(surface_path("C:\\x.surf"), None);
    assert_eq!(surface_path("FFC\\Rot.surf"), Some(vec!["FFC", "Rot.surf"]));
}

/// Bodies with every colour source, and a macro body with its own colour number.
fn colour_stream() -> Vec<u8> {
    let at = |i: f64| prism(0, 0x0301, [1000.0 * i, 0.0, 0.0], [1000.0 * i + 500.0, 200.0, 3000.0]);
    let mut s = Vec::new();
    s.extend(with_tail(at(0.0), &surface_tail("FFC\\AKZENTWAND\\FFC-Rot.surf"), 1));
    s.extend(with_tail(at(1.0), &surface_tail("parkett.surf"), 1));
    s.extend(with_tail(at(2.0), &[0; 16], 21));
    s.extend(with_tail(at(3.0), &surface_tail("Missing.surf"), 99));
    s.extend(with_tail(at(4.0), &surface_tail("Missing.surf"), 1));
    let shelf = with_tail(prism(0, 0x0301, [0.0; 3], [500.0, 500.0, 500.0]), &[0; 8], 21);
    s.extend(definition(3, "Shelf", &[representation(true, &shelf)]));
    s.extend(placement(3, "Shelf", MOVE));
    s
}

fn colour_files() -> Memory {
    Memory::new(&[
        ("animation.cfg", cfg(2, 2, &[(1, [255, 255, 255]), (21, [73, 73, 73])])),
        ("design/FFC/AkzentWand/FFC-Rot.surf", surf([255, 0, 0], None, None)),
        ("design/Parkett.surf", surf([200, 200, 200], Some("FFC\\PARKETT\\FFC-Parkett.jpg"), Some(&middle_preview(1)))),
    ])
}

#[test]
fn paints_bodies_from_the_project_folder() {
    let drawing = parse(&file(3, "Colours", &colour_stream())).unwrap();
    let painted = paint(&drawing, &mut colour_files());
    assert!(painted.active);
    assert_eq!(
        painted.bodies,
        [
            Paint::Surface { rgb: [255, 0, 0], textured: false },
            Paint::Surface { rgb: [50, 50, 50], textured: true },
            Paint::Number([73, 73, 73]),
            Paint::Fallback,
            Paint::Number([255, 255, 255]),
        ]
    );
    assert_eq!(painted.macros, [vec![Paint::Number([73, 73, 73])]]);
    let loaded = build(&drawing, Some(&painted)).unwrap();
    for layer in &loaded.layers {
        assert_eq!(layer.colors.as_ref().map(Vec::len), Some(layer.vertex_count()), "{}", layer.name);
    }
    let other = loaded.layers.iter().find(|l| l.name == "Other").unwrap();
    let fallback = Paint::Fallback.rgba(Category::Other.color());
    let colours: Vec<[u8; 4]> = other.elements.iter().map(|&(_, first, _)| other.colors.as_ref().unwrap()[other.indices[first as usize] as usize]).collect();
    assert_eq!(colours, [[255, 0, 0, 255], [50, 50, 50, 255], [73, 73, 73, 255], fallback, [255, 255, 255, 255]]);
    let macros = loaded.layers.iter().find(|l| l.name == "Macros").unwrap();
    assert!(macros.colors.as_ref().unwrap().iter().all(|c| *c == [73, 73, 73, 255]));
    assert_eq!(props_of(&loaded, drawing.bodies[0].offset)["Surface"], "FFC\\AKZENTWAND\\FFC-Rot.surf");
    assert_eq!(props_of(&loaded, drawing.bodies[3].offset)["Surface"], "Missing.surf");
    let info = |key: &str| loaded.project.info.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    assert_eq!(info("Allplan colours (visible bodies)").as_deref(), Some("surface 2 (textured 1), colour number 2, category colour 1"));
    assert_eq!(info("Allplan project files").as_deref(), Some("animation.cfg: version 2 (2 colours); surfaces found: 2 of 3"));
}

#[test]
fn bytes_without_a_project_folder_keep_category_colours() {
    let source = Source::Bytes { name: "tb000141.ndw".into(), data: Arc::new(file(3, "Colours", &colour_stream())) };
    let model = crate::loaders::load_with(&source, &Progress::default()).unwrap();
    assert!(model.layers.iter().all(|l| l.colors.is_none()));
    assert!(model.project.info.iter().any(|(k, v)| k == "Allplan colours" && v.starts_with("category colours")));
    // An empty project folder keeps them too.
    let drawing = parse(&file(3, "Colours", &colour_stream())).unwrap();
    let painted = paint(&drawing, &mut Memory::new(&[]));
    assert!(!painted.active);
    assert!(build(&drawing, Some(&painted)).unwrap().layers.iter().all(|l| l.colors.is_none()));
}

#[test]
fn finds_project_files_case_insensitively_on_disk() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!("allplan-colours-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("design").join("FFC").join("RASEN")).unwrap();
    std::fs::write(root.join("design").join("FFC").join("RASEN").join("FFC-Rasen-5.surf"), surf([59, 73, 41], None, None)).unwrap();
    std::fs::write(root.join("ANIMATION.CFG"), cfg(3, 4, &[(1, [255, 255, 255])])).unwrap();
    let mut s = with_tail(prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]), &surface_tail("ffc\\rasen\\ffc-rasen-5.surf"), 1);
    s.extend(with_tail(prism(0, 0x0301, [2000.0, 0.0, 0.0], [3000.0, 200.0, 3000.0]), &[0; 8], 1));
    let path = root.join("tb000114.ndw");
    std::fs::write(&path, file(3, "Terrain", &s)).unwrap();
    let model = crate::loaders::load_with(&Source::File(path), &Progress::default());
    let _ = std::fs::remove_dir_all(&root);
    let model = model.unwrap();
    let layer = model.layers.iter().find(|l| l.name == "Other").unwrap();
    let colors = layer.colors.as_ref().unwrap();
    assert_eq!(colors.first(), Some(&[59, 73, 41, 255]));
    assert_eq!(colors.last(), Some(&[255, 255, 255, 255]));
}

#[test]
fn broken_surfaces_and_tables_do_not_panic() {
    let inputs = [
        surf([200, 200, 200], Some("FFC\\PARKETT\\FFC-Parkett.jpg"), Some(&middle_preview(1))),
        cfg(3, 4, &[(1, [255, 255, 255]), (21, [73, 73, 73]), (300, [1, 2, 3])]),
    ];
    let mut seed = 0xD1B5_4A32_D192_ED03u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for input in &inputs {
        for cut in 0..input.len() {
            let _ = surface_color(&input[..cut]);
            let _ = color_table(&input[..cut]);
        }
        for round in 0..500 {
            let mut fuzz = input.clone();
            for _ in 0..(1 + round % 20) {
                let at = (next() as usize) % fuzz.len();
                fuzz[at] = next() as u8;
            }
            let _ = surface_color(&fuzz);
            let _ = color_table(&fuzz);
        }
    }
    for _ in 0..200 {
        let tail: Vec<u8> = (0..64).map(|_| next() as u8).collect();
        let _ = surface_name(&tail);
    }
}

/// A building structure (§11.2): elements in the tempuri namespace under a prefix, the root
/// without, a BOM in front.
fn structure_xml(nodes: &str) -> String {
    format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<NemetschekBuildingStructure xmlns:x=\"http://tempuri.org/XMLSchema.xsd\"><x:BuildingStructureNodes>{nodes}</x:BuildingStructureNodes></NemetschekBuildingStructure>"
    )
}

/// A node in a `BuildingStructureChildNode` (or, `in_construction`, a `ConstructionChildNode`),
/// with attributes to skip, its files and its child nodes.
fn xml_node(kind: &str, name: &str, files: &[u32], children: &str, in_construction: bool) -> String {
    let item = if in_construction { "ConstructionChildNode" } else { "BuildingStructureChildNode" };
    let list = if kind == "Construction" { "ConstructionNodes" } else { "BuildingStructureNodes" };
    let files: String = files.iter().map(|id| format!("<x:File ID=\"{id}\"/>")).collect();
    format!(
        "<x:{item}><x:{kind} Name=\"{name}\"><x:Attributes><x:InternalAttribute><x:Integer>7</x:Integer><x:String>x</x:String></x:InternalAttribute></x:Attributes><x:Files>{files}</x:Files><x:{list}>{children}</x:{list}></x:{kind}></x:{item}>"
    )
}

/// A drawing file with one visible box at `x` (mm) and, `auxiliary`, an opening.
fn small_drawing(name: &str, x: f64, auxiliary: bool) -> Vec<u8> {
    let mut s = prism(0, 0x0301, [x, 0.0, 0.0], [x + 1000.0, 200.0, 3000.0]);
    if auxiliary {
        s.extend(prism(1, 0x0301, [x + 100.0, 0.0, 100.0], [x + 900.0, 200.0, 900.0]));
    }
    file(3, name, &s)
}

/// A scratch folder under `target/`, removed on drop.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!("allplan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, data: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reads_the_building_structure_by_local_name() {
    let house = xml_node("Storey", "Ground floor", &[1], "", true) + &xml_node("Storey", "Roof", &[2, 1], "", true);
    let xml = structure_xml(
        &(xml_node("UserDefinedStructureChildNode", "Variant A", &[], &(xml_node("Site", "Site", &[5], "", false) + &xml_node("Construction", "House", &[6], &house, false)), false)
            + &xml_node("UserDefinedStructureChildNode", " Variant B ", &[4], "", false)),
    );
    let tops = read_structure(&xml).unwrap();
    assert_eq!(tops.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Variant A", "Variant B"]);
    let plan = plan_structure(&tops, &Levels::new());
    let labels: Vec<&str> = plan.groups.iter().map(|g| g.label.as_str()).collect();
    assert_eq!(labels, ["Variant A / Site", "Variant A / House", "Variant A / Ground floor", "Variant A / Roof", "Variant B"]);
    let files: Vec<(u32, usize)> = plan.files.iter().map(|f| (f.0, f.1)).collect();
    assert_eq!(files, [(5, 0), (6, 1), (1, 2), (2, 3), (4, 4)]);
    assert_eq!(plan.files[0].2, "tb000005.ndw");
    assert_eq!(plan.references, 6);
    assert!(read_structure("<not xml").is_none());
}

#[test]
fn opens_a_project_folder() {
    let scratch = Scratch::new("project");
    let root = scratch.0.join("Test.prj");
    let ground = xml_node("Storey", "Ground floor", &[1], "", true)
        + &xml_node("Storey", "Roof", &[2, 1], "", true)
        + &xml_node("Storey", "Cellar", &[3], "", true);
    let xml = structure_xml(
        &(xml_node("UserDefinedStructureChildNode", "Variant A", &[], &xml_node("Construction", "House", &[], &ground, false), false)
            + &xml_node("UserDefinedStructureChildNode", "Variant B ", &[4], "", false)),
    );
    scratch.write("Test.prj/bim/ALLPLAN_BIM_BuildingStructure.xml", xml);
    scratch.write("Test.prj/tb000001.ndw", small_drawing("Ground", 0.0, true));
    scratch.write("Test.prj/TB000002.NDW", small_drawing("Roof", 2000.0, false));
    scratch.write("Test.prj/tb000004.ndw", small_drawing("Variant", 0.0, false));
    scratch.write("Test.prj/tb000009.ndw", small_drawing("Not in the structure", 9000.0, false));
    scratch.write("Test.prj/animation.cfg", cfg(2, 2, &[(1, [255, 255, 255])]));

    let project = read_project(&root).unwrap();
    assert_eq!(project.plan.tops, ["Variant A", "Variant B"]);
    assert_eq!((project.plan.references, project.missing.clone()), (5, vec![3]));
    assert_eq!(project.drawings.iter().map(|d| d.number).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!(project.shown_top(), 0);
    assert_eq!(project.top_counts()[0], Counts { files: 2, visible: 2, auxiliary: 1, placements: 0, lines: 0 });

    let model = crate::loaders::load_with(&Source::File(root.clone()), &Progress::default()).unwrap();
    assert_eq!(model.format, "Allplan");
    let layers: Vec<(&str, bool)> = model.layers.iter().map(|l| (l.name.as_str(), l.hidden)).collect();
    assert_eq!(
        layers,
        [("Variant A / Ground floor", false), ("Variant A / Roof", false), ("Variant B", true), ("Variant A / Auxiliary bodies", true)]
    );
    // Every layer has vertex colours: animation.cfg (colour number 0 is not in it) or the category.
    assert!(model.layers.iter().all(|l| l.colors.as_ref().is_some_and(|c| c.len() == l.vertex_count())));
    // Ids are unique over the files: the boxes of files 1 and 4 sit at the same offset.
    let ids: Vec<u64> = model.layers.iter().flat_map(|l| l.elements.iter().map(|e| e.0)).collect();
    let unique: std::collections::HashSet<u64> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len());
    let id = model.layers[0].elements[0].0;
    assert_eq!(id, 1 << 32 | STREAM_START as u64);
    let props: serde_json::Value = serde_json::from_str(&model.props[&id]).unwrap();
    assert_eq!((props["Storey"].as_str(), props["Drawing file"].as_str()), (Some("Ground floor"), Some("000001 Ground")));
    assert_eq!(props["Category"], "Other");
    let info = |key: &str| model.project.info.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default();
    assert_eq!(info("Allplan building structure"), "2 top-level nodes, 5 references to drawing files, 1 missing, 0 unreadable");
    assert!(info("Allplan shown node").starts_with("Variant A"));
    assert_eq!(info("Allplan group Variant A / Ground floor"), "1 drawing files, 1 bodies, 1 auxiliary, 0 macro placements, 0 2D lines at z 0 mm");
}

#[test]
fn a_project_folder_without_structure_opens_all_drawing_files() {
    let scratch = Scratch::new("plain");
    let root = scratch.0.join("Plain.prj");
    scratch.write("Plain.prj/TB000003.NDW", small_drawing("Three", 3000.0, false));
    scratch.write("Plain.prj/tb000001.ndw", small_drawing("One", 0.0, false));
    scratch.write("Plain.prj/notes.txt", "no drawing");
    scratch.write("Plain.prj/BIM/Allplan_BIM_BuildingStructure.xml", "<broken");
    let project = read_project(&root).unwrap();
    assert!(!project.plan.structure);
    assert_eq!(project.plan.tops, ["Plain.prj"]);
    assert_eq!(project.drawings.iter().map(|d| d.number).collect::<Vec<_>>(), [1, 3]);
    let loaded = build_project(&project).unwrap();
    assert_eq!(loaded.layers.iter().map(|l| (l.name.as_str(), l.elements.len())).collect::<Vec<_>>(), [("Plain.prj", 2)]);

    std::fs::create_dir_all(scratch.0.join("Empty.prj")).unwrap();
    let error = read_project(&scratch.0.join("Empty.prj")).err().unwrap();
    assert!(error.contains("no drawing files"), "{error}");
    // Only loaders that open folders take folders.
    std::fs::create_dir_all(scratch.0.join("Model.obj")).unwrap();
    let error = crate::loaders::load_with(&Source::File(scratch.0.join("Model.obj")), &Progress::default()).err().unwrap();
    assert!(error.contains("folders open only"), "{error}");
}

/// A 2D line (0x82) or polyline (0x84) record with key `key` through `points` (mm).
fn line_record(points: &[[f64; 2]], key: Key) -> Vec<u8> {
    let class = if points.len() == 2 { 0x82 } else { 0x84 };
    let mut r = header(class, 0, points.len() as u16, 0);
    for p in points {
        r.extend(p[0].to_le_bytes());
        r.extend(p[1].to_le_bytes());
    }
    keyed(r, key)
}

/// The z values of a layer, in metres.
fn heights(layer: &Layer) -> Vec<f32> {
    let mut z: Vec<f32> = layer.positions.chunks_exact(3).map(|p| p[2]).collect();
    z.sort_by(f32::total_cmp);
    z.dedup();
    z
}

#[test]
fn draws_2d_lines_that_are_not_part_of_a_3d_element() {
    let mut s = keyed(prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]), (5, 1));
    s.extend(line_record(&[[0.0, 0.0], [1000.0, 0.0]], (0, 0)));
    s.extend(line_record(&[[0.0, 1000.0], [1000.0, 1000.0], [1000.0, 2000.0]], (0, 0)));
    // The plan outline of the body: not drawn.
    s.extend(line_record(&[[0.0, 200.0], [1000.0, 200.0]], (5, 1)));
    // A key without a 3D body: drawn.
    s.extend(line_record(&[[0.0, 3000.0], [0.0, 4000.0]], (6, 1)));
    // Not finite, too far out, a line with three points: unreadable.
    s.extend(line_record(&[[f64::NAN, 0.0], [1.0, 0.0]], (0, 0)));
    s.extend(line_record(&[[2e7, 0.0], [1.0, 0.0]], (0, 0)));
    let mut three = line_record(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]], (0, 0));
    three[4] = 0x82;
    s.extend(three);
    // Stale data at the end of the stream (byte 0 & 7 != 0): no record.
    let mut stale = line_record(&[[0.0, 5000.0], [1000.0, 5000.0]], (0, 0));
    stale[0] = 0x7B;
    s.extend(stale);
    let drawing = parse(&file(3, "Plan", &s)).unwrap();
    let classes: Vec<(u8, usize)> = drawing.lines.iter().map(|l| (l.class, l.points.len())).collect();
    assert_eq!(classes, [(0x82, 2), (0x84, 3), (0x82, 2)]);
    assert_eq!((drawing.lines_with_3d, drawing.lines_unreadable), (1, 3));

    let loaded = build(&drawing, None).unwrap();
    let lines = loaded.layers.iter().find(|l| l.name == "2D lines").unwrap();
    assert!(!lines.hidden && lines.elements.is_empty());
    assert_eq!(lines.triangle_count(), 2 * 4);
    assert_eq!(heights(lines), [0.01]);
    assert!(lines.normals.chunks_exact(3).all(|n| n == [0.0, 0.0, 1.0]));
    let info = loaded.project.info.iter().find(|(k, _)| k == "Allplan 2D lines").map(|(_, v)| v.as_str());
    assert_eq!(info, Some("2 lines and 1 polylines (4 segments drawn); 1 part of a 3D element and 3 unreadable, not drawn at z 0 mm"));

    // A drawing file with 2D lines only opens too.
    let only = parse(&file(3, "Plot", &line_record(&[[0.0, 0.0], [5000.0, 0.0]], (0, 0)))).unwrap();
    assert_eq!(build(&only, None).unwrap().layers.len(), 1);
}

/// A storey whose attributes point at a level model and its bottom plane (§12.2).
fn storey_xml(name: &str, files: &[u32], model: &str, bottom: i64) -> String {
    let files: String = files.iter().map(|id| format!("<x:File ID=\"{id}\"/>")).collect();
    format!(
        "<x:BuildingStructureChildNode><x:Storey Name=\"{name}\"><x:Attributes>\
             <x:InternalAttribute Key=\"325adb67-b049-4781-a41a-877eada7d218\"><x:String Value=\"{model}\"/></x:InternalAttribute>\
             <x:InternalAttribute><x:Key>{BOTTOM_PLANE_KEY}</x:Key><x:Integer Value=\"{bottom}\"/></x:InternalAttribute>\
             <x:InternalAttribute Key=\"806EA91C-6428-4af2-8917-E63B343D3372\"><x:Integer Value=\"99\"/></x:InternalAttribute>\
             </x:Attributes><x:Files>{files}</x:Files></x:Storey></x:BuildingStructureChildNode>"
    )
}

const LEVEL_MODEL: &str = "{8A3B7E1C-0000-4000-8000-00000000ABCD}";

fn level_model_xml() -> String {
    let plane = |kind: &str, number: u32, height: f64| {
        format!("<{kind} ObjectGuid=\"{number:08X}-0000-0000-0000-000000000000\"><HeightLevel>{height}</HeightLevel></{kind}>")
    };
    format!(
        "<?xml version=\"1.0\"?><Levelmodel ObjectGuid=\"{}\"><Building>{}{}</Building><PlanePairs><Planepair Name=\"Ground floor\">{}{}</Planepair></PlanePairs></Levelmodel>",
        LEVEL_MODEL.to_lowercase(),
        plane("BottomPlane", 5, -150.0),
        plane("TopPlane", 6, 2650.0),
        plane("BottomPlane", 10, 2800.0),
        plane("TopPlane", 11, 5600.0)
    )
}

#[test]
fn draws_2d_lines_on_their_storey() {
    let scratch = Scratch::new("lines");
    let root = scratch.0.join("Lines.prj");
    let xml = structure_xml(&xml_node(
        "UserDefinedStructureChildNode",
        "House",
        &[],
        &(xml_node("Site", "Site", &[3], "", false) + &storey_xml("Ground floor", &[1], LEVEL_MODEL, 5) + &storey_xml("Upper floor", &[2], LEVEL_MODEL, 10)),
        false,
    ));
    scratch.write("Lines.prj/BIM/Allplan_BIM_BuildingStructure.xml", xml);
    scratch.write("Lines.prj/BIM/Allplan_BIM_LevMo_House.xml", level_model_xml());
    let plan = |key: Key| {
        let mut s = prism(0, 0x0301, [0.0; 3], [1000.0, 200.0, 3000.0]);
        s.extend(line_record(&[[0.0, 0.0], [4000.0, 0.0]], key));
        s
    };
    scratch.write("Lines.prj/tb000001.ndw", file(3, "Ground floor plan", &plan((0, 0))));
    scratch.write("Lines.prj/tb000002.ndw", file(3, "Upper floor plan", &plan((7, 1))));
    scratch.write("Lines.prj/tb000003.ndw", file(3, "Site plan", &line_record(&[[0.0, 0.0], [9000.0, 9000.0]], (0, 0))));

    let project = read_project(&root).unwrap();
    let z: Vec<(&str, f64)> = project.plan.groups.iter().map(|g| (g.label.as_str(), g.z)).collect();
    assert_eq!(z, [("House / Site", 0.0), ("House / Ground floor", -150.0), ("House / Upper floor", 2800.0)]);
    let loaded = build_project(&project).unwrap();
    let layer = |name: &str| loaded.layers.iter().find(|l| l.name == name).unwrap_or_else(|| panic!("no layer {name}"));
    assert_eq!(heights(layer("House / Site / 2D lines")), [0.01]);
    assert_eq!(heights(layer("House / Ground floor / 2D lines")), [-0.14]);
    assert_eq!(heights(layer("House / Upper floor / 2D lines")), [2.81]);
    assert!(layer("House / Ground floor / 2D lines").colors.as_ref().unwrap().iter().all(|c| *c == Paint::Fallback.rgba(LINE_COLOR)));

    // A drawing file of the project opened on its own lies on the same storey; as bytes at 0.
    assert_eq!(file_height(&root.join("tb000002.ndw")), Some(2800.0));
    let alone = crate::loaders::load_with(&Source::File(root.join("tb000002.ndw")), &Progress::default()).unwrap();
    let lines = alone.layers.iter().find(|l| l.name == "2D lines").unwrap();
    assert_eq!(heights(lines), [2.81]);
    let data = std::fs::read(root.join("tb000002.ndw")).unwrap();
    let bytes = crate::loaders::load_with(&Source::Bytes { name: "tb000002.ndw".into(), data: Arc::new(data) }, &Progress::default()).unwrap();
    assert_eq!(heights(bytes.layers.iter().find(|l| l.name == "2D lines").unwrap()), [0.01]);
    assert_eq!(file_height(&scratch.0.join("tb000002.ndw")), None);
}

/// Checks a real drawing file against the tables of spec §7.2 to §7.8, when `ALLPLAN_SAMPLE`
/// holds its path. The samples are not in the repository.
#[test]
fn optional_sample_from_env() {
    let Ok(path) = std::env::var("ALLPLAN_SAMPLE") else { return };
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let file_name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().to_lowercase();
    let drawing = parse(&data).expect("Allplan sample");
    let visible = drawing.bodies.iter().filter(|b| !b.auxiliary).count();
    let auxiliary = drawing.bodies.len() - visible;
    let explicit = drawing.bodies.iter().filter(|b| b.kind == 4).count();
    let prisms = drawing.bodies.len() - explicit;
    let linked = drawing.bodies.iter().filter(|b| b.element.is_some()).count();
    let mut codes = std::collections::BTreeMap::new();
    for body in &drawing.bodies {
        if let Some((group, subtype)) = body.element.and_then(|e| drawing.elements[e].type_code) {
            *codes.entry(format!("{group:02X} {subtype:02X}")).or_insert(0usize) += 1;
        }
    }
    // §7.2/§7.4 boxes: the drawing's own visible bodies, without macro bodies (v0.3) and 2D lines (v0.6).
    let solid_bounds = build(&drawing, None).ok().map(|loaded| {
        let positions: Vec<f32> = loaded
            .layers
            .iter()
            .filter(|l| !l.hidden && l.name != Category::Macros.name() && l.name != "2D lines")
            .flat_map(|l| l.positions.iter().copied())
            .collect();
        bounds(&positions)
    });
    eprintln!(
        "{file_name}: \"{}\", {} pages, {visible} bodies, {auxiliary} auxiliary, kind 1/0 {prisms}, kind 4 {explicit}, \
             linked {linked}, type codes {codes:?}, skipped clip {} / no faces {} / unreadable {}, bounds {solid_bounds:?}",
        drawing.name, drawing.pages, drawing.skipped_clip, drawing.skipped_no_faces, drawing.skipped_unreadable
    );
    // §7.2 and §7.4
    type Range = [(f32, f32); 3];
    let table: [(&str, usize, &str, usize, usize, usize, usize, Option<Range>); 8] = [
        ("tb000141", 26, "1st basement floor plan", 91, 38, 96, 33, Some([(3880.0, 15855.0), (-20150.0, -5380.0), (-3169.5, 1074.7)])),
        ("tb000151", 64, "GF floor plan", 93, 50, 106, 37, Some([(4000.0, 15855.0), (-20150.0, -5500.0), (-650.0, 4024.7)])),
        ("tb000110", 2, "QUICKSTART 01.1", 0, 0, 0, 0, None),
        ("tb000732", 3, "Floor slab", 1, 0, 1, 0, Some([(3950.0, 15908.5), (-20200.0, -5450.0), (-3400.0, -3100.0)])),
        // §7.4 (v0.2.1)
        ("tb000452", 110, "GF additions (3D furniture)", 1, 0, 1, 0, Some([(8000.0, 15209.9), (-20150.0, -15345.0), (-650.0, 2600.0)])),
        ("tb000114", 25, "Outdoor facilities, terrain", 102, 4, 103, 3, Some([(0.0, 47374.6), (-38491.7, 0.0), (-3650.0, 1000.0)])),
        ("tb003080", 4, "1st basement - sections", 0, 12, 12, 0, None),
        ("tb001501", 12, "Section A calculation result", 0, 0, 0, 0, None),
    ];
    if let Some(&(_, pages, name, want_visible, want_auxiliary, want_prisms, want_explicit, range)) =
        table.iter().find(|row| file_name.starts_with(row.0))
    {
        assert_eq!(drawing.pages, pages);
        assert_eq!(drawing.name, name);
        assert_eq!((visible, auxiliary), (want_visible, want_auxiliary));
        assert_eq!((prisms, explicit), (want_prisms, want_explicit));
        if let Some(range) = range {
            let (lo, hi) = solid_bounds.expect("bodies");
            for k in 0..3 {
                let (min, max) = (range[k].0 / 1000.0, range[k].1 / 1000.0);
                assert!((lo[k] - min).abs() < 6e-4 && (hi[k] - max).abs() < 6e-4, "axis {k}: {lo:?} {hi:?}");
            }
        }
    }
    // §7.3: shown bodies (auxiliary included), linked bodies and bodies per type code.
    type Codes = &'static [(&'static str, usize)];
    let table: [(&str, Option<&str>, usize, usize, Codes); 4] = [
        ("tb000141", None, 129, 129, &[("01 01", 36), ("01 03", 1), ("01 07", 1), ("01 0E", 3), ("01 3E", 1), ("01 47", 48), ("09 3D", 13), ("09 5F", 1), ("59 16", 7), ("59 17", 12), ("59 2B", 6)]),
        ("tb000151", None, 143, 140, &[("01 01", 35), ("01 03", 1), ("01 0E", 2), ("01 3E", 1), ("01 47", 50), ("09 01", 3), ("09 3D", 10), ("09 5F", 1), ("59 16", 11), ("59 17", 13), ("59 18", 1), ("59 1B", 1), ("59 2A", 2), ("59 2B", 9)]),
        ("tb000732", None, 1, 1, &[("01 07", 1)]),
        ("tb000624", Some("Chimney"), 1, 1, &[("01 0A", 1)]),
    ];
    if let Some(&(_, name, shown, want_linked, want_codes)) = table.iter().find(|row| file_name.starts_with(row.0)) {
        if let Some(name) = name {
            assert_eq!(drawing.name, name);
        }
        assert_eq!((drawing.bodies.len(), linked), (shown, want_linked));
        let want: std::collections::BTreeMap<String, usize> = want_codes.iter().map(|&(c, n)| (c.to_string(), n)).collect();
        assert_eq!(codes, want);
    }
    if file_name.starts_with("tb000141") {
        for (name, want) in [("WA-RFC", [2.75, 0.24, 9.0, 2.16, 5.94]), ("Insulation not analyzed", [2.95, 0.08, 4.0, 0.32, 0.944])] {
            let found = drawing.bodies.iter().filter_map(|b| b.element.map(|e| &drawing.elements[e])).any(|e| {
                e.name == name
                    && e.type_code == Some((0x01, 0x01))
                    && e.quantities.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1e-6)
            });
            assert!(found, "no wall {name:?} with quantities {want:?}");
        }
    }
    // §7.5: macro placements, the bodies they place (auxiliary included) and their world box.
    let count = |want: fn(&Placed) -> bool| drawing.placements.iter().filter(|p| want(&p.placed)).count();
    let mut bodies = 0;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut names: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for placement in &drawing.placements {
        let definition = match placement.placed {
            Placed::Resolved(i) => Some(&drawing.macros[i]),
            _ => None,
        };
        let name = if placement.name.is_empty() { definition.map(|d| d.name.clone()).unwrap_or_default() } else { placement.name.clone() };
        *names.entry(name).or_default() += 1;
        for body in definition.iter().flat_map(|d| &d.bodies) {
            bodies += 1;
            for p in place(body, &placement.matrix).0 {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    let (resolved, without, unknown) = (
        count(|p| matches!(p, Placed::Resolved(_))),
        count(|p| *p == Placed::Without3d),
        count(|p| *p == Placed::UnknownMacro),
    );
    eprintln!(
        "{file_name}: {} placements, resolved {resolved}, without 3D {without}, unknown {unknown}, {bodies} macro bodies, box {lo:?}..{hi:?}",
        drawing.placements.len()
    );
    type Box3 = [(f64, f64); 3];
    let table: [(&str, usize, usize, usize, usize, usize, Box3, &[(&str, usize)]); 3] = [
        ("tb000152", 25, 25, 0, 0, 3268, [(5176.5, 15513.5), (-15170.0, -5820.0), (-5.0, 2450.0)], &[("Hall cupboard", 4), ("Kitchen chair", 3)]),
        ("tb000162", 105, 104, 1, 0, 104, [(10290.0, 15830.0), (-21720.0, -20080.0), (2600.0, 3760.0)], &[]),
        ("tb000141", 13, 13, 0, 0, 463, [(4445.0, 15735.6), (-20070.0, -5580.0), (-3100.0, -350.0)], &[("ID-WD", 4)]),
    ];
    if let Some(&(_, want_placements, want_resolved, want_without, want_unknown, want_bodies, range, want_names)) =
        table.iter().find(|row| file_name.starts_with(row.0))
    {
        assert_eq!(
            (drawing.placements.len(), resolved, without, unknown, bodies),
            (want_placements, want_resolved, want_without, want_unknown, want_bodies)
        );
        for k in 0..3 {
            assert!((lo[k] - range[k].0).abs() <= 0.5 && (hi[k] - range[k].1).abs() <= 0.5, "axis {k}: {lo:?} {hi:?}");
        }
        for &(name, want) in want_names {
            assert_eq!(names.get(name).copied().unwrap_or(0), want, "placements named {name:?}");
        }
    }
    // §7.8: the 2D lines and polylines drawn, their segments and xy box; on its own in its project
    // folder tb000141 lies on its storey.
    let lines = drawing.lines.iter().filter(|l| l.class == 0x82).count();
    let polylines = drawing.lines.len() - lines;
    let segments: usize = drawing.lines.iter().map(|l| l.points.len() - 1).sum();
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in drawing.lines.iter().flat_map(|l| &l.points) {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let height = file_height(std::path::Path::new(&path));
    eprintln!("{file_name}: {lines} lines, {polylines} polylines, {segments} segments, xy {lo:?}..{hi:?}, storey height {height:?}");
    type Box2 = [(f64, f64); 2];
    let table: [(&str, usize, usize, usize, Option<Box2>); 6] = [
        ("tb000141", 239, 2, 243, Some([(4000.0, 15815.5), (-20150.0, -5500.0)])),
        ("tb000151", 315, 28, 454, Some([(4000.0, 15849.9), (-20150.0, -5500.0)])),
        ("tb000113", 607, 0, 607, Some([(0.0, 20965.8), (-38491.7, 0.0)])),
        ("tb000121", 8, 0, 8, Some([(4080.0, 15769.7), (-20070.0, -5580.0)])),
        ("tb000110", 0, 0, 0, None),
        ("tb000152", 0, 0, 0, None),
    ];
    if let Some(&(_, want_lines, want_polylines, want_segments, range)) = table.iter().find(|row| file_name.starts_with(row.0)) {
        assert_eq!((lines, polylines, segments), (want_lines, want_polylines, want_segments));
        if let Some(range) = range {
            for k in 0..2 {
                assert!((lo[k] - range[k].0).abs() <= 0.5 && (hi[k] - range[k].1).abs() <= 0.5, "axis {k}: {lo:?} {hi:?}");
            }
        }
    }
    if file_name.starts_with("tb000141") {
        if let Some(height) = height {
            assert_eq!(height, -3100.0);
        }
    }
    // §7.6: colours of the drawing's own visible bodies, from the project folder of the sample.
    let folder = std::path::Path::new(&path).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    let painted = paint(&drawing, &mut Folder::new(&folder));
    let visible: Vec<(&Body, Paint)> =
        drawing.bodies.iter().zip(painted.bodies.iter().copied()).filter(|(b, _)| !b.auxiliary).collect();
    let (mut textured, mut plain, mut number, mut fallback) = (0, 0, 0, 0);
    for (_, paint) in &visible {
        match paint {
            Paint::Surface { textured: true, .. } => textured += 1,
            Paint::Surface { .. } => plain += 1,
            Paint::Number(_) => number += 1,
            Paint::Fallback => fallback += 1,
        }
    }
    eprintln!("{file_name}: colours of {} visible bodies: surface {textured} textured / {plain}, number {number}, fallback {fallback}", visible.len());
    let table: [(&str, usize, usize, usize, usize, usize); 3] =
        [("tb000141", 91, 20, 2, 69, 0), ("tb000151", 93, 18, 26, 49, 0), ("tb000114", 102, 55, 0, 47, 0)];
    if let Some(&(_, want_visible, want_textured, want_plain, want_number, want_fallback)) =
        table.iter().find(|row| file_name.starts_with(row.0))
    {
        assert_eq!(
            (visible.len(), textured, plain, number, fallback),
            (want_visible, want_textured, want_plain, want_number, want_fallback)
        );
    }
    // (colour number or surface name, bodies, RGB)
    enum By {
        Number(u16),
        Surface(&'static str),
    }
    let colours: &[(By, usize, [u8; 3])] = if file_name.starts_with("tb000141") {
        &[
            (By::Number(1), 51, [255, 255, 255]),
            (By::Surface("QS-Material-01.surf"), 16, [94, 61, 38]),
            (By::Number(21), 9, [73, 73, 73]),
            (By::Surface("FFC\\AKZENTWAND\\FFC-Rot.surf"), 1, [255, 0, 0]),
            (By::Surface("Glas.surf"), 1, [239, 241, 245]),
        ]
    } else if file_name.starts_with("tb000114") {
        &[(By::Surface("ffc\\rasen\\ffc-rasen-5.surf"), 7, [59, 73, 41])]
    } else {
        &[]
    };
    for (by, want, rgb) in colours {
        let picked: Vec<[u8; 3]> = visible
            .iter()
            .filter_map(|(body, paint)| match (by, paint) {
                (By::Number(n), Paint::Number(c)) if body.color_number == *n => Some(*c),
                (By::Surface(name), Paint::Surface { rgb, .. })
                    if body.surface.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(name)) =>
                {
                    Some(*rgb)
                }
                _ => None,
            })
            .collect();
        assert_eq!(picked.len(), *want, "bodies for {rgb:?}");
        for c in picked {
            assert!(c.iter().zip(rgb).all(|(a, b)| a.abs_diff(*b) <= 1), "{c:?} instead of {rgb:?}");
        }
    }
}

/// Checks a whole project folder against spec §7.7, when `ALLPLAN_PROJECT` holds the path of
/// `QuickStart.prj`. The samples are not in the repository.
#[test]
fn optional_project_from_env() {
    let Ok(path) = std::env::var("ALLPLAN_PROJECT") else { return };
    let dir = std::path::Path::new(&path);
    let started = web_time::Instant::now();
    let project = read_project(dir).expect("Allplan project");
    let loaded = build_project(&project).expect("Allplan project layers");
    let elapsed = started.elapsed();
    let tops = project.top_counts();
    let shown = project.shown_top();
    eprintln!(
        "{path}: {} top-level nodes, {} references, {} missing, {} unreadable, {} files read in {elapsed:?}; shown {:?}",
        project.plan.tops.len(),
        project.plan.references,
        project.missing.len(),
        project.unreadable.len(),
        project.drawings.len(),
        project.plan.tops.get(shown)
    );
    for (top, counts) in project.plan.tops.iter().zip(&tops) {
        eprintln!("  {top:?}: {counts:?}");
    }
    for (group, counts) in project.plan.groups.iter().zip(project.group_counts()) {
        eprintln!("  {:?}: {counts:?}", group.label);
    }
    if !dir.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("QuickStart.prj")) {
        return;
    }
    let names = &project.plan.tops;
    assert_eq!(names.len(), 11);
    assert_eq!(names[0], "START");
    for i in 1..=10 {
        assert_eq!(names[i], format!("Unit {i:02}"));
    }
    assert_eq!((project.plan.references, project.missing.len(), project.unreadable.len()), (316, 0, 0));
    assert_eq!(names[shown], "Unit 01");
    assert_eq!(tops[shown], Counts { files: 31, visible: 431, auxiliary: 172, placements: 376, lines: 2256 });
    let groups = project.group_counts();
    for (label, want) in [
        ("Unit 01 / Site", 102),
        ("Unit 01 / Detached house", 1),
        ("Unit 01 / Foundations", 1),
        ("Unit 01 / 1st basement", 95),
        ("Unit 01 / Ground floor", 106),
        ("Unit 01 / 1st upper floor", 96),
        ("Unit 01 / 2nd upper floor", 30),
    ] {
        let index = project.plan.groups.iter().position(|g| g.label == label).unwrap_or_else(|| panic!("no group {label:?}"));
        assert_eq!(groups[index].visible, want, "{label}");
    }
    let total = tops.iter().fold(Counts::default(), |mut a, c| {
        a.add(*c);
        a
    });
    assert_eq!((total.visible, total.auxiliary, total.placements), (4276, 1771, 3801));
    // §7.8: 2D elements drawn and storey height per group of "Unit 01".
    for (label, want_lines, want_z) in [
        ("Unit 01 / Site", 981, 0.0),
        ("Unit 01 / Detached house", 8, 0.0),
        ("Unit 01 / 1st basement", 243, -3100.0),
        ("Unit 01 / Ground floor", 427, -150.0),
        ("Unit 01 / 1st upper floor", 425, 2800.0),
        ("Unit 01 / 2nd upper floor", 172, 5750.0),
    ] {
        let index = project.plan.groups.iter().position(|g| g.label == label).unwrap_or_else(|| panic!("no group {label:?}"));
        assert_eq!((groups[index].lines, project.plan.groups[index].z), (want_lines, want_z), "{label}");
    }
    let foundations = project.plan.groups.iter().position(|g| g.label == "Unit 01 / Foundations").unwrap();
    assert_eq!(groups[foundations].lines, 0);
    // Only the layers of "Unit 01" start visible.
    for layer in &loaded.layers {
        assert_eq!(layer.hidden, !layer.name.starts_with("Unit 01 /") || layer.name.ends_with("Auxiliary bodies"), "{}", layer.name);
    }
}
