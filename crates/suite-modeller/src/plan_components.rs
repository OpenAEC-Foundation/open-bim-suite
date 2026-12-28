//! A 2D component of the library as what a floor plan draws of a placed object: an object type
//! names the component, and every object of that type is drawn by it on a plan, in place of what
//! the plan would cut of it or see of it. A plan that draws the class as it stands (see
//! [`Drawn`]) goes on doing so, and so does a structural plan and the 3D view. An elevation and a
//! section have components of their own (`suite_app`, `drawings/faces.rs`).
//!
//! The component is laid at its own size, its middle on the middle of the object, turned and
//! mirrored with it. It is not stretched to the object: a drawing says a size. A type can have
//! another component for a level of detail: a plan draws the one of the level it shows.

use crate::app::kinds::modeller::base::Shown;
use crate::drawing::view_look::Drawn;
use bim_core::{Element, ElementId, Model, Shape};
use bim_library::detail::Detail;
use bim_library::object::ObjectType;
use bim_library::Library;
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// The type element `e` is drawn by the component of on a floor plan, where the library has that
/// with a drawing. None for a door and a window: these have a symbol of their own.
fn pictured<'a>(e: &Element, library: &'a Library) -> Option<&'a ObjectType> {
    if !matches!(&e.shape, Shape::Point(p) if p.opening.is_none()) {
        return None;
    }
    library.object_type(e.object_type.as_deref()?).filter(|t| t.plan_component.as_deref().is_some_and(|id| bim_library::component::drawing(id).is_some()))
}

/// Says of the `pieces` element `e` shows that a floor plan draws them by a symbol.
pub(crate) fn mark(e: &Element, library: &Library, pieces: &mut [Shown]) {
    if pictured(e, library).is_some() {
        for piece in pieces {
            piece.symbol = Some((0, (piece.positions.len() / 3) as u32));
        }
    }
}

/// An object with its component laid where it stands.
pub(crate) struct Laid {
    pub id: ElementId,
    pub class: &'static str,
    /// From what height to what height the object stands.
    pub heights: (f64, f64),
    /// The lines of its component, and the levels of detail with one of their own.
    every: Lines,
    own: Vec<(Detail, Lines)>,
}

type Lines = Vec<[[f64; 2]; 2]>;

impl Laid {
    /// What a plan that shows it at `detail` draws.
    pub fn lines(&self, detail: Detail) -> &[[[f64; 2]; 2]] {
        self.own.iter().find(|(of, _)| *of == detail).map_or(&self.every, |(_, lines)| lines)
    }

    /// Whether a plan that shows from `low` to `high` has the object on it, and draws it by its
    /// symbol by what its presentation says.
    pub fn on(&self, (low, high): (f64, f64), presentation: &serde_json::Value) -> bool {
        self.heights.0 < high && self.heights.1 > low && Drawn::of(presentation, self.class) != Some(Drawn::Geometry)
    }
}

/// The objects of `model` a floor plan draws by a component.
pub(crate) fn laid(model: &Model, library: &Library) -> Vec<Laid> {
    if library.object_types.iter().all(|t| t.plan_component.is_none()) {
        return Vec::new();
    }
    let mut drawn: HashMap<&str, Vec<[DVec2; 2]>> = HashMap::new();
    let mut all = Vec::new();
    for e in model.iter() {
        let Some(ty) = pictured(e, library) else { continue };
        let Some(every) = ty.plan_component.as_deref() else { continue };
        let Shape::Point(p) = e.shape_in_project(&model.grid) else { continue };
        let (at, turn): (DVec3, DVec2) = (p.at, DVec2::from_angle(p.rotation));
        let hand = if p.mirrored { -1.0 } else { 1.0 };
        let place = |q: DVec2| (at.truncate() + turn.rotate(DVec2::new(q.x * hand, q.y))).to_array();
        let mut lay = |id| drawn.entry(id).or_insert_with(|| centred(id)).iter().map(|l| l.map(place)).collect::<Lines>();
        let own = ty.plan_at.keys().filter_map(|level| Some((*level, ty.plan_component_at(*level).filter(|id| *id != every)?))).map(|(level, id)| (level, lay(id))).collect();
        all.push(Laid { id: e.id, class: e.class(), heights: (at.z, at.z + p.size.z), every: lay(every), own });
    }
    all
}

/// The lines of component `id` in metres, round their middle.
fn centred(id: &str) -> Vec<[DVec2; 2]> {
    let lines = crate::document::component_outline(id).map(|piece| piece.lines).unwrap_or_default();
    let (lo, hi) = lines.iter().flatten().map(|q| DVec2::from(*q)).fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(q), hi.max(q)));
    lines.iter().map(|l| l.map(|q| DVec2::from(q) - (lo + hi) / 2.0)).collect()
}
