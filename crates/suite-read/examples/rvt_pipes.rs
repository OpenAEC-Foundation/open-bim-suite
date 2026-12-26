//! The pipes of a Revit file as a model of their own, for the browser build of the viewer: the
//! sewer under the ground floor and the drains in the building (`scene::pipes`). The default 3D
//! view of a file often hides its pipes, so the model made of that view has none.
//!
//!   cargo run --release -p suite-read --example rvt_pipes -- model.rvt Sewer.ifcx [floor in m]
//!
//! `floor` is the level under which a pipe counts as sewer (0 without).

use glam::Vec3;
use suite_domain::scene::pipes::{pipe_layers, Pipe};

const FT: f64 = 0.3048;

fn main() {
    suite_read::install();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, rest @ ..] = args.as_slice() else { return eprintln!("give a Revit file and the IFCX file to write") };
    let floor: f32 = rest.first().and_then(|f| f.parse().ok()).unwrap_or(0.0);
    let doc = match rvt_read::Document::open(std::path::Path::new(from)) {
        Ok(doc) => doc,
        Err(e) => return eprintln!("Cannot read Revit file: {e}"),
    };
    let point = |p: [f64; 3]| Vec3::new((p[0] * FT) as f32, (p[1] * FT) as f32, (p[2] * FT) as f32);
    let pipes: Vec<Pipe> = doc
        .mep_curves_by_chain()
        .into_iter()
        .flat_map(|(_, _, curves)| curves)
        .filter(|c| c.kind == "pipe")
        .filter_map(|c| Some(Pipe { id: c.id, from: point(c.p0?), to: point(c.p1?), diameter: (c.width? * FT) as f32 }))
        .collect();
    let layers = pipe_layers(&pipes, floor);
    for layer in &layers {
        println!("{}: {} pipes", layer.name, layer.elements.len());
    }
    let name = std::path::Path::new(to).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let model = suite_domain::model::Model::new(std::path::PathBuf::from(&name), "Pipes", layers);
    let mut document = suite_domain::document::Document::default();
    document.recognise(&model);
    let text = suite_domain::export::ifcx::write_value(&model, &document, &name, true).to_string();
    match std::fs::write(to, &text) {
        Ok(()) => println!("{to}: {:.1} MB", text.len() as f64 / 1048576.0),
        Err(e) => eprintln!("{to}: {e}"),
    }
}
