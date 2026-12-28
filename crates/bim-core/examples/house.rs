//! The kernel in a program of its own, without a window: a house of four walls with a door, on a
//! floor. It prints how much there is of everything and writes the shape as an OBJ file.
//!
//!   cargo run -p bim-core --example house -- house.obj
//!
//! What it shows: elements are definitions (a wall is its axis, its height and its thickness), the
//! model works their solids out, a door cuts its own opening, and what cannot be made is refused
//! with a reason. Nothing here needs the app; `bim-core` and the crates it stands on are all
//! that is built.

use glam::{DVec2, DVec3};
use bim_core::mesh::Mesh;
use bim_core::{Element, Model, OpeningKind, PlanarDef, PlanarForm, PointDef, PointRole, Refusal, Shape, SlabRole, TileGrid};
use std::fmt::Write;

fn planar(form: PlanarForm, thickness: f64) -> Shape {
    Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None })
}

/// The house, in metres. Its corner stands where a surveyor would have it: far from zero the
/// kernel is as precise as beside it.
fn house(corner: DVec2, size: DVec2) -> Result<Model, Refusal> {
    let mut model = Model::new(TileGrid::default());
    let grid = model.grid;
    let corners = [DVec2::ZERO, DVec2::new(size.x, 0.0), size, DVec2::new(0.0, size.y)].map(|c| corner + c);
    let floor = PlanarForm::Slab { outline: corners.to_vec(), holes: Vec::new(), top: 0.0, bulges: Vec::new(), role: SlabRole::Floor, slope: None };
    model.add(Element::in_project(&grid, "Floor", None, planar(floor, 0.25)))?;
    for k in 0..4 {
        let wall = PlanarForm::Wall { start: corners[k], end: corners[(k + 1) % 4], base: 0.0, height: 2.8 };
        model.add(Element::in_project(&grid, format!("Wall {}", k + 1), None, planar(wall, 0.2)))?;
    }
    let door = PointDef { at: (corner + DVec2::new(size.x / 2.0, 0.0)).extend(0.0), rotation: 0.0, size: DVec3::new(0.93, 0.2, 2.315), opening: Some(OpeningKind::Door), mirrored: false, role: PointRole::Object };
    model.add(Element::in_project(&grid, "Door", None, Shape::Point(door)))?;
    Ok(model)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let corner = DVec2::new(155_000.0, 463_000.0);
    let model = house(corner, DVec2::new(8.0, 6.0)).map_err(|why| format!("refused: {why:?}"))?;
    let (mut obj, mut count) = (String::new(), 0);
    for element in model.iter() {
        let parts = model.evaluate(element.id).map_err(|why| format!("{}: {why:?}", element.name))?;
        println!("{:8} {:10} {:7.3} m³", element.name, element.class(), parts.iter().map(|p| p.solid.volume()).sum::<f64>());
        writeln!(obj, "o {}", element.name)?;
        for part in &parts {
            let mesh = Mesh::of(&part.solid).map_err(|why| format!("{}: {why:?}", element.name))?;
            // (the file has its zero at the corner of the house)
            let origin = model.grid.origin(part.tile) - corner.extend(0.0);
            for p in &mesh.positions {
                let p = origin + *p;
                writeln!(obj, "v {:.4} {:.4} {:.4}", p.x, p.y, p.z)?;
            }
            for t in mesh.indices.chunks_exact(3) {
                writeln!(obj, "f {} {} {}", count + t[0] + 1, count + t[1] + 1, count + t[2] + 1)?;
            }
            count += mesh.positions.len() as u32;
        }
    }
    // a wall without a length is no wall: refused, with the reason, and the model as it was
    let nothing = PlanarForm::Wall { start: corner, end: corner, base: 0.0, height: 2.8 };
    let mut more = model.clone();
    println!("a wall without a length: {:?}", more.add(Element::in_project(&model.grid, "Nothing", None, planar(nothing, 0.2))).expect_err("refused"));
    if let Some(to) = std::env::args().nth(1) {
        std::fs::write(&to, obj)?;
        println!("{to}: {count} points");
    }
    Ok(())
}
