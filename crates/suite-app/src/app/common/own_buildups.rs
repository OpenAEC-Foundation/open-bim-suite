//! The build-ups a tool's strip makes of a material and a thickness: shared by the Modeller, which
//! places them, and the Library, which keeps them.

use bim_library::{BuildUp, Layer, Library, Role};

/// The build-up of `role` of one layer of `material`, `thickness` thick: the library's own
/// where it has one, else one to add to it, under an id that says what it is
/// ("own.wall.sand-lime-300"). What a material and a thickness picked in a tool's strip make.
pub fn one_layer(library: &Library, role: Role, material: &str, thickness: f64) -> BuildUp {
    let mm = format!("{:.1}", thickness * 1000.0);
    let id = format!("own.{}.{material}-{}", role.name().to_lowercase(), mm.trim_end_matches('0').trim_end_matches('.'));
    let wanted = BuildUp::new(&id, role, vec![Layer::new(material, thickness)]);
    library.matching(&wanted).cloned().unwrap_or(wanted)
}
