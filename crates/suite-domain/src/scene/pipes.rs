//! The pipes of a building as a model of their own: the sewer under the ground floor and the
//! drains in the building, from the lines and diameters a file has of them (a Revit file keeps
//! its pipes as a line with a diameter; its default 3D view often hides them). A planning in 4D
//! links the sewer as a step of its own, before the floor is laid over it.

use super::stages::{Made, Mesh};
use crate::model::Layer;
use glam::Vec3;

/// A pipe: what its file knows it by, the ends of its centre line and its diameter (metres).
#[derive(Debug, Clone, PartialEq)]
pub struct Pipe {
    pub id: u64,
    pub from: Vec3,
    pub to: Vec3,
    pub diameter: f32,
}

/// The pipes as layers: those that lie under `floor` altogether as "Sewer under the floor", the
/// others as "Drainage in the building". Each is an element named after what it is and its
/// diameter; a pipe runs half its diameter past its ends, so a bend closes.
pub fn pipe_layers(pipes: &[Pipe], floor: f32) -> Vec<Layer> {
    let mut sewer = Made::new("Sewer under the floor", [0.78, 0.42, 0.16], 500_000);
    let mut drains = Made::new("Drainage in the building", [0.55, 0.57, 0.6], 600_000);
    for pipe in pipes {
        let Some(dir) = (pipe.to - pipe.from).try_normalize() else { continue };
        if pipe.diameter <= 0.0 {
            continue;
        }
        let under = pipe.from.z.max(pipe.to.z) < floor;
        let past = dir * pipe.diameter / 2.0;
        let mut mesh = Mesh::default();
        mesh.rod(pipe.from - past, pipe.to + past, pipe.diameter / 2.0, 12);
        let size = (pipe.diameter * 1000.0).round();
        let props = serde_json::json!({
            "Name": format!("{} \u{f8}{size:.0}", if under { "Sewer pipe" } else { "Drain pipe" }),
            "IfcType": "IfcPipeSegment",
            "Tag": pipe.id.to_string(),
            "Diameter": format!("{size:.0} mm"),
            "Length": crate::document::metres_text(pipe.from.distance(pipe.to), 3),
            "Where": if under { "Under the ground floor" } else { "In the building" },
        });
        if under { &mut sewer } else { &mut drains }.element(mesh, props);
    }
    vec![sewer.layer, drains.layer].into_iter().filter(|l| !l.elements.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipes_under_the_floor_are_the_sewer_the_others_the_drains() {
        let pipes = [
            Pipe { id: 1, from: Vec3::new(0.0, 0.0, -0.5), to: Vec3::new(4.0, 0.0, -0.54), diameter: 0.125 },
            // a riser through the floor is no sewer under it
            Pipe { id: 2, from: Vec3::new(4.0, 0.0, -0.5), to: Vec3::new(4.0, 0.0, 2.8), diameter: 0.1 },
            Pipe { id: 3, from: Vec3::new(4.0, 0.0, 2.8), to: Vec3::new(4.0, 3.0, 2.8), diameter: 0.04 },
            // no length, no pipe
            Pipe { id: 4, from: Vec3::ZERO, to: Vec3::ZERO, diameter: 0.1 },
        ];
        let layers = pipe_layers(&pipes, 0.0);
        assert_eq!(layers.iter().map(|l| (l.name.as_str(), l.elements.len())).collect::<Vec<_>>(), [("Sewer under the floor", 1), ("Drainage in the building", 2)]);
        let said: serde_json::Value = serde_json::from_str(&layers[0].props[0].1).unwrap();
        assert_eq!((said["Name"].as_str(), said["Diameter"].as_str(), said["Tag"].as_str(), said["IfcType"].as_str()), (Some("Sewer pipe \u{f8}125"), Some("125 mm"), Some("1"), Some("IfcPipeSegment")));
        // the pipe is as thick as its diameter and runs half of it past its ends
        let (lo, hi) = layers[0].positions.chunks_exact(3).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(Vec3::new(p[0], p[1], p[2])), hi.max(Vec3::new(p[0], p[1], p[2]))));
        assert!((lo.x + 0.0625).abs() < 2e-3 && (hi.x - 4.0625).abs() < 2e-3 && (hi.y - lo.y - 0.125).abs() < 6e-3, "{lo} {hi}");
        assert!(pipe_layers(&[], 0.0).is_empty());
    }
}
