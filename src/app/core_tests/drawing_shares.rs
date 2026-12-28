//! What each part of making a drawing takes, on models made here. Run by hand:
//! `cargo test --release -p open-3d-viewer --lib the_shares_of_a_drawing -- --ignored --nocapture`.

use super::opening_time::building;
use crate::loaders;
use crate::drawing::{section_at, visible, Shown};
use std::sync::Arc;
use std::time::Instant;

/// The least time of three (ms), and what was made.
fn least<T>(work: impl Fn() -> T) -> (f64, T) {
    let took = || {
        let start = Instant::now();
        let made = work();
        (start.elapsed().as_secs_f64() * 1e3, made)
    };
    let (first, made) = took();
    ((0..2).map(|_| took().0).fold(first, f64::min), made)
}

/// A section across the middle and an elevation of the whole: the faces found, the depth image, the walk of
/// the edges along it, and what is left (the cut, its outlines and the feature edges).
#[test]
#[ignore = "a measurement; run it by name"]
fn the_shares_of_a_drawing() {
    let read = |count| loaders::load_first(&[loaders::Source::Bytes { name: "building.ifc".into(), data: Arc::new(building(count)) }], &loaders::Progress::default()).expect("the building");
    for (name, model) in [("a building of 20 000 elements", read(20_000)), ("100 000 boxes", crate::bench::synthetic(100_000))] {
        let (lo, hi) = (model.bounds.min, model.bounds.max);
        println!("{name}, {} triangles (times in ms):", model.triangle_count());
        for (what, from) in [("a section", (lo[1] + hi[1]) / 2.0), ("an elevation", lo[1] - 1.0)] {
            // u along x, v up, the depth along y
            let depth = hi[1] - from + 1.0;
            let line = [[f64::from(lo[0]) - 1.0, f64::from(from)], [f64::from(hi[0]) + 1.0, f64::from(from)]];
            let (whole, cut) = least(|| section_at(&model, Shown::all(), line[0], line[1], f64::from(depth)));
            let (found, faces) = least(|| {
                let mut faces = Vec::new();
                for layer in &model.layers {
                    for t in layer.indices.chunks_exact(3) {
                        let c = [0, 1, 2].map(|k| {
                            let p = &layer.positions[3 * t[k] as usize..];
                            [p[0], p[2], p[1] - from]
                        });
                        if c.iter().any(|p| p[2] > 0.0) && c.iter().any(|p| p[2] < depth) {
                            faces.push(c);
                        }
                    }
                }
                faces
            });
            // (the image is as large as the faces, whatever the edges are)
            let one = [[[lo[0], lo[2], depth], [hi[0], hi[2], depth]]];
            let (image, _) = least(|| visible(&faces, &one));
            // two sides of every face: more edges than a drawing walks, which has each once
            let sides: Vec<[[f32; 3]; 2]> = faces.iter().flat_map(|t| [[t[0], t[1]], [t[1], t[2]]]).collect();
            let (walked, _) = least(|| visible(&faces, &sides));
            println!(
                "  {what}: whole {whole:.0} ms ({} lines seen), faces found {found:.0} ms, depth image {image:.0} ms ({:.0}% of the whole), {} edges walked at most {:.0} ms",
                cut.below.len(), 100.0 * image / whole, sides.len(), walked - image
            );
        }
    }
}
