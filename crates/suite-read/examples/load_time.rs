//! How long each file takes to read: `cargo run --release -p suite-read --example load_time -- a.ifc b.ifcx`
//! Each is read three times; the times, the triangles and the elements are printed.

use suite_domain::loaders::{self, Progress, Source};

fn main() {
    suite_read::install();
    for path in std::env::args().skip(1) {
        let source = Source::File(path.clone().into());
        for turn in 0..3 {
            let start = std::time::Instant::now();
            match loaders::load_stack(std::slice::from_ref(&source), &Progress::default()) {
                Ok(model) => {
                    let elements: usize = model.layers.iter().map(|l| l.elements.len()).sum();
                    println!("{path}: turn {turn}: {:.2} s, {} layers, {} triangles, {elements} element ranges, {} with properties", start.elapsed().as_secs_f32(), model.layers.len(), model.triangle_count(), model.props.len());
                }
                Err(e) => {
                    println!("{path}: {e}");
                    break;
                }
            }
        }
    }
}
