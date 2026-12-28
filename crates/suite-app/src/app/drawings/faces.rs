//! A 2D component of the library as what an elevation or an upright section draws of a placed
//! object it looks straight at: an object type names one for its front, its back and its side,
//! each with another for a level of detail. The component is drawn in place of the edges of the
//! object. It lies on the side that is seen, its foot at the foot of the object and its middle on
//! the middle; what stands before it covers it, and the object goes on covering what is behind.
//!
//! An object the section cuts, or sees askew, is drawn by its own shape, and so is one of a class
//! the view draws as it stands.

use crate::app::App;
use crate::document::{component_outline, CutPlane};
use crate::drawing::view_look::Drawn;
use bim_core::{Element, Shape};
use bim_library::object::{Face, ObjectType};
use bim_library::Library;
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// An object drawn by a component: its id in the scene, and the lines (u, v, depth).
#[derive(Debug, Clone, PartialEq)]
pub struct Faced {
    pub id: u64,
    pub lines: Vec<[[f32; 3]; 2]>,
}

/// Looking within this cosine of square to a side is looking straight at it (one degree).
const STRAIGHT: f64 = 0.999_848;
/// How far the lines lie before the side (metres), so it does not cover them.
const BEFORE: f64 = 0.005;

/// The type of element `e`, where it names a component for one of its sides. A door and a window
/// are drawn by their parts.
fn faced<'a>(e: &Element, library: &'a Library) -> Option<&'a ObjectType> {
    if !matches!(&e.shape, Shape::Point(p) if p.opening.is_none()) {
        return None;
    }
    library.object_type(e.object_type.as_deref()?).filter(|t| !t.faces.is_empty())
}

/// The lines of component `id` in metres: across from its middle, and up from its foot.
fn standing(id: &str) -> Vec<[DVec2; 2]> {
    let lines = component_outline(id).map(|piece| piece.lines).unwrap_or_default();
    let (lo, hi) = lines.iter().flatten().map(|q| DVec2::from(*q)).fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(q), hi.max(q)));
    let foot = DVec2::new((lo.x + hi.x) / 2.0, lo.y);
    lines.iter().map(|l| l.map(|q| DVec2::from(q) - foot)).collect()
}

impl App {
    /// Whether the elements of a class have a component for one of their sides.
    pub(crate) fn has_faces(&self, class: &str) -> bool {
        self.library.object_types.iter().any(|t| !t.faces.is_empty()) && self.modeller.model.iter().any(|e| e.class() == class && faced(e, &self.library).is_some())
    }

    /// The objects view `path`, cut along `plane`, draws by a component. `shift` is what the
    /// modelled elements are moved by in the scene, `id_of` their id there (none: not shown).
    pub(crate) fn faced_objects(&self, path: &str, plane: CutPlane, shift: DVec3, id_of: impl Fn(u64) -> Option<u64>) -> Vec<Faced> {
        if plane.level.is_some() || self.library.object_types.iter().all(|t| t.faces.is_empty()) {
            return Vec::new();
        }
        let presentation = self.document.view_presentation(path);
        let Some(along) = (DVec2::from(plane.to) - DVec2::from(plane.from)).try_normalize() else { return Vec::new() };
        let looks = along.perp();
        let model = &self.modeller.model;
        let mut drawn: HashMap<&str, Vec<[DVec2; 2]>> = HashMap::new();
        let mut levels = HashMap::new();
        let mut all = Vec::new();
        for e in model.iter() {
            let Some(ty) = faced(e, &self.library) else { continue };
            let class = e.class();
            if Drawn::of(presentation, class) == Some(Drawn::Geometry) {
                continue;
            }
            let Shape::Point(p) = e.shape_in_project(&model.grid) else { continue };
            let turn = DVec2::from_angle(p.rotation);
            // from its own directions (to its right, to its back) to those of the plan
            let hand = if p.mirrored { -1.0 } else { 1.0 };
            let out = |q: DVec2| turn.rotate(DVec2::new(q.x * hand, q.y));
            let place = |q: DVec2, up: f64| DVec3::from(plane.seen(((p.at.truncate() + out(q)).extend(p.at.z + up) + shift).to_array()));
            let half = p.size.truncate() / 2.0;
            // wholly beyond the cut, and not too far to be seen
            let depths = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| place(half * DVec2::new(x, y), 0.0).z);
            let near = depths.into_iter().fold(f64::INFINITY, f64::min);
            if near < -1e-6 || near >= plane.depth {
                continue;
            }
            // the side it is seen from: its component as it lies there. That of the side is drawn
            // as its right side is seen, with the front at the left; on the left side it is turned
            let sides: [(Face, DVec2, DVec2); 4] = [(Face::Front, DVec2::NEG_Y, DVec2::X), (Face::Back, DVec2::Y, DVec2::NEG_X), (Face::Side, DVec2::X, DVec2::Y), (Face::Side, DVec2::NEG_X, DVec2::Y)];
            let Some((face, normal, across)) = sides.into_iter().find(|(_, normal, _)| out(*normal).dot(looks) < -STRAIGHT) else { continue };
            let level = *levels.entry(class).or_insert_with(|| self.class_level(path, class));
            let level = self.most_by_phase(path, class, &e.phase).map_or(level, |most| level.min(most.level()));
            let Some(component) = ty.face_component_at(face, level) else { continue };
            let Some(id) = id_of(e.id.0) else { continue };
            let lines = drawn.entry(component).or_insert_with(|| standing(component));
            let lay = |q: DVec2| (place(normal * half + across * q.x, q.y) - DVec3::Z * BEFORE).as_vec3().to_array();
            all.push(Faced { id, lines: lines.iter().map(|l| l.map(lay)).collect() });
        }
        all
    }
}
