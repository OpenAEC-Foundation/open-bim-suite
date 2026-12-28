//! The sides of a wall or a slab that are finished in a material of their own: paint, tiles. A
//! finish has no thickness; it goes along with its element however that is changed.

use crate::mesh::Mesh;
use crate::{Element, Part, PlanarDef, PlanarForm, Shape};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

/// A face this near to the outermost one of its side lies on it (metres).
const FLUSH: f64 = 2e-3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Of a wall: the right of its way, and the left.
    Outside,
    Inside,
    /// Of a slab.
    Top,
    Bottom,
    Edge,
}

/// The finish of one side: the key of its material.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paint {
    pub side: Side,
    pub material: String,
}

impl Side {
    /// The sides `e` has that can be finished.
    pub fn of(e: &Element) -> &'static [Side] {
        match &e.shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => &[Side::Outside, Side::Inside],
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => &[Side::Top, Side::Bottom, Side::Edge],
            _ => &[],
        }
    }

    /// The side of `e` a face looking along `normal` is of.
    fn at(e: &Element, normal: DVec3) -> Option<Side> {
        match &e.shape {
            Shape::Planar(PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => {
                // (square to its way, also when it stands out of plumb)
                let way = (*end - *start).try_normalize()?;
                let across = normal.truncate().dot(DVec2::new(way.y, -way.x));
                (normal.truncate().dot(way).abs() < 0.02 && across.abs() > 0.7).then_some(if across > 0.0 { Side::Outside } else { Side::Inside })
            }
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { .. }, .. }) => Some(match normal.z {
                z if z > 0.17 => Side::Top,
                z if z < -0.17 => Side::Bottom,
                _ => Side::Edge,
            }),
            _ => None,
        }
    }
}

/// The finishes of an element, ready to be looked up for the faces of its parts.
pub struct Finishes<'a> {
    element: &'a Element,
    /// All corners of its parts: a face with one of them well before it is an inner one.
    corners: Vec<DVec3>,
}

impl<'a> Finishes<'a> {
    /// None for an element without a finish.
    pub fn of(element: &'a Element, parts: &[Part]) -> Option<Self> {
        (!element.paint.is_empty()).then(|| Self { element, corners: parts.iter().flat_map(|p| p.solid.positions.iter().copied()).collect() })
    }

    /// The finish of the face through `p` looking along `normal`: its side, and the key of its
    /// material.
    pub fn at(&self, p: DVec3, normal: DVec3) -> Option<(Side, &'a str)> {
        let side = match self.element.arc() {
            Some(arc) => return self.on_arc(&arc, p, normal),
            None => Side::at(self.element, normal)?,
        };
        let paint = self.element.paint.iter().find(|f| f.side == side)?;
        // the faces between two layers stay bare; a slab with a shape of its own has more than
        // one plane a side, and its edges turn inwards
        let shaped = self.element.surface.is_some() || side == Side::Edge;
        let outermost = || self.corners.iter().all(|q| (*q - p).dot(normal) < FLUSH);
        (shaped || outermost()).then_some((side, paint.material.as_str()))
    }

    /// As [`Finishes::at`], of a wall along an arc: its two sides are where they are out of its axis.
    fn on_arc(&self, arc: &crate::bowed::Arc, p: DVec3, normal: DVec3) -> Option<(Side, &'a str)> {
        let Shape::Planar(wall) = &self.element.shape else { return None };
        let (along, left) = arc.along(p.truncate())?;
        let across = normal.truncate().dot(arc.at(along).1.perp());
        let side = if left < 0.0 { Side::Outside } else { Side::Inside };
        let faces = across.abs() > 0.9 && (across < 0.0) == (left < 0.0);
        let paint = self.element.paint.iter().find(|f| f.side == side)?;
        (faces && left.abs() > wall.total_thickness() / 2.0 - FLUSH).then_some((side, paint.material.as_str()))
    }

    /// How much of each side is finished (square metres).
    pub fn areas(&self, parts: &[Part]) -> Vec<(Side, f64)> {
        let mut out: Vec<(Side, f64)> = Vec::new();
        for mesh in parts.iter().filter_map(|p| Mesh::of(&p.solid).ok()) {
            for t in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                let Some((side, _)) = self.at(a, mesh.normals[t[0] as usize]) else { continue };
                let area = (b - a).cross(c - a).length() / 2.0;
                match out.iter_mut().find(|(s, _)| *s == side) {
                    Some((_, sum)) => *sum += area,
                    None => out.push((side, area)),
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildUpDef, LayerDef, Model, Opening};

    fn layer(material: &str) -> LayerDef {
        LayerDef { material: material.into(), thickness: 0.1, cavity: false }
    }

    #[test]
    fn the_outside_of_a_layered_wall_is_finished_and_its_layers_and_reveals_are_not() {
        let mut model = Model::default();
        let form = PlanarForm::Wall { start: DVec2::ZERO, end: DVec2::new(4.0, 0.0), base: 0.0, height: 3.0 };
        let hole = Opening { along: 1.0, sill: 1.0, width: 1.0, height: 1.0, framing: None };
        let build_up = Some(BuildUpDef { id: "wall".into(), layers: vec![layer("brick"), layer("block")] });
        let shape = Shape::Planar(PlanarDef { form, thickness: 0.2, openings: vec![hole], build_up });
        let mut e = Element::in_project(&model.grid, "Wall", None, shape);
        e.paint = vec![Paint { side: Side::Outside, material: "white".into() }];
        let id = model.add(e).unwrap();
        let (e, parts) = (model.get(id).unwrap(), model.evaluate(id).unwrap());
        let finishes = Finishes::of(e, &parts).unwrap();
        let areas = finishes.areas(&parts);
        assert_eq!(areas.len(), 1);
        assert!(areas[0].0 == Side::Outside && (areas[0].1 - 11.0).abs() < 1e-6, "{areas:?}");
        // its outside is on the right of its way
        assert_eq!(finishes.at(DVec3::new(0.5, -0.1, 0.5), -DVec3::Y), Some((Side::Outside, "white")));
        assert_eq!(finishes.at(DVec3::new(0.5, 0.1, 0.5), DVec3::Y), None);
    }

    #[test]
    fn a_finish_is_kept_under_the_same_words() {
        let paint = Paint { side: Side::Bottom, material: "white".into() };
        assert_eq!(serde_json::to_string(&paint).unwrap(), r#"{"side":"bottom","material":"white"}"#);
    }
}
