//! Converts a model file the desktop reads (a Revit file among them) into a file the browser
//! build of the viewer opens: IFCX, the viewer's own project file, with one node per element
//! holding its class, name, properties, colour and mesh, and the levels of the model.
//!
//!   cargo run --release -p suite-domain --example convert_model -- model.rvt model.ifcx

use std::path::Path;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        eprintln!("usage: convert_model <model file> <output .ifcx or .ifc>");
        std::process::exit(2);
    };
    let start = Instant::now();
    let model = match suite_domain::loaders::load(Path::new(&from)) {
        Ok(model) => model,
        Err(e) => {
            eprintln!("{from}: {e}");
            std::process::exit(1);
        }
    };
    let read = start.elapsed().as_secs_f32();
    let elements: usize = model.layers.iter().map(|l| l.elements.len()).sum();
    eprintln!("read {from} in {read:.1} s: {} layers, {elements} elements, {} triangles, {} levels", model.layers.len(), model.triangle_count(), model.project.levels.len());
    let mut document = suite_domain::document::Document::default();
    document.recognise(&model);
    if let Err(e) = suite_domain::export::save(&model, &document, Path::new(&to), true) {
        eprintln!("{to}: {e}");
        std::process::exit(1);
    }
    let bytes = std::fs::metadata(&to).map(|m| m.len()).unwrap_or(0);
    eprintln!("written {to} in {:.1} s: {:.1} MB", start.elapsed().as_secs_f32() - read, bytes as f64 / 1e6);
}
