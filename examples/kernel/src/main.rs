//! How much there is of a wall with a window in it, asked of the kernel of Open BIM Suite by a
//! program that is no part of it.
//!
//!   cd examples/kernel && cargo run
//!
//! `bim-core` needs no window, no 3D view and none of the readers. An element is what defines it
//! (a wall: its axis, its height and its thickness); the model works the solid out.

use bim_core::{Element, Model, OpeningKind, PlanarDef, PlanarForm, PointDef, PointRole, Refusal, Shape, TileGrid};
use glam::{DVec2, DVec3};

/// The volume of a wall of `length` × `height` × `thickness` metres, with a window of `window`
/// metres wide and high in the middle of it.
fn wall_volume(length: f64, height: f64, thickness: f64, window: DVec2) -> Result<f64, Refusal> {
    let mut model = Model::new(TileGrid::default());
    let grid = model.grid;
    let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(length, 0.0), base: 0.0, height };
    let wall = Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None });
    let wall = model.add(Element::in_project(&grid, "Wall", None, wall))?;
    let at = DVec3::new(length / 2.0, 0.0, (height - window.y) / 2.0);
    let window = PointDef { at, rotation: 0.0, size: DVec3::new(window.x, thickness, window.y), opening: Some(OpeningKind::Window), mirrored: false, role: PointRole::Object };
    model.add(Element::in_project(&grid, "Window", None, Shape::Point(window)))?;
    Ok(model.evaluate(wall)?.iter().map(|part| part.solid.volume()).sum())
}

fn main() {
    match wall_volume(5.0, 2.8, 0.2, DVec2::new(1.2, 1.5)) {
        Ok(volume) => println!("{volume:.3} m³"),
        Err(why) => eprintln!("refused: {why:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_takes_its_part_out_of_the_wall() {
        let volume = wall_volume(5.0, 2.8, 0.2, DVec2::new(1.2, 1.5)).unwrap();
        assert!((volume - (5.0 * 2.8 - 1.2 * 1.5) * 0.2).abs() < 1e-9, "{volume}");
        assert!(wall_volume(0.0, 2.8, 0.2, DVec2::new(1.2, 1.5)).is_err(), "a wall without a length is refused");
    }
}
