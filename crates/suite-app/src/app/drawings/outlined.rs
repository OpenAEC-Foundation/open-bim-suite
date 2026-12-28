//! What a view at LOD 200 draws of the beams, objects and systems: a box each, or a band (see `crate::drawing::outlined`). The model with the boxes in it is kept, for the views that show
//! the same elements so.

use crate::app::App;
use crate::drawing::outlined::{Lies, Outline};
use crate::hatching::{Look, Whole};
use crate::model::Model;
use bim_core::{LinearKind, ProfileDef, Shape};
use glam::{DVec3, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

/// How an element of class `class` that was not modelled here lies, where it is a box at LOD 200. On
/// a plan a door and a window are none: it shows them by their leaves.
fn boxed(class: &str, plan: bool) -> Option<Lies> {
    match class {
        "IfcBeam" | "IfcColumn" | "IfcMember" => Some(Lies::Any),
        "IfcDoor" | "IfcDoorStandardCase" | "IfcWindow" | "IfcWindowStandardCase" => (!plan).then_some(Lies::Thin),
        "IfcFurniture" | "IfcFurnishingElement" | "IfcSystemFurnitureElement" | "IfcSanitaryTerminal" | "IfcUnitaryEquipment" | "IfcBoiler" | "IfcPump" | "IfcFan" | "IfcTank" => Some(Lies::Upright),
        _ => None,
    }
}

/// A model with boxes in it: of which model, which elements, and itself.
pub type Kept = Option<(u64, Vec<u64>, Arc<Model>)>;

impl App {
    /// `model` as a view shows it that draws its elements `whole`, or as `looks` says of one. On a
    /// plan a door and a window keep their shape: their sign stands in it.
    pub(crate) fn outlined(&mut self, model: Arc<Model>, whole: Whole, looks: Option<&HashMap<u64, Look>>, plan: bool) -> Arc<Model> {
        let at_200 = |id: u64| looks.and_then(|l| l.get(&id)).and_then(|l| l.whole).unwrap_or(whole) == Whole::Plain;
        if whole != Whole::Plain && !looks.is_some_and(|l| l.values().any(|l| l.whole == Some(Whole::Plain))) {
            return model;
        }
        let shown = self.modeller.shown;
        let mut boxes = HashMap::new();
        // the systems among them, whose bands are made once it is known they are needed
        let mut systems = Vec::new();
        // and the elements of an opened file, whose ways are read from their faces
        let mut read: HashMap<u64, Lies> = HashMap::new();
        for (class, id) in model.layers.iter().flat_map(|l| l.elements.iter().map(|e| (&*l.name, e.0))) {
            if boxes.contains_key(&id) || !at_200(id) || systems.last().is_some_and(|s: &(u64, _, _)| s.0 == id) {
                continue;
            }
            let key = model.element_key(id);
            if self.models.get(key.model as usize).is_none_or(|entry| Some(entry.model.id) != shown) {
                if let Some(lies) = boxed(class, plan) {
                    read.insert(id, lies);
                }
                continue;
            }
            let Some(element) = self.modeller.model.get(bim_core::ElementId(key.source)) else { continue };
            let ways = match &element.shape {
                // (a tube is shown without its hollow, as a box is)
                Shape::Linear(l) if element.linear_kind().is_some_and(bim_core::LinearKind::is_member) && tube(&l.profile) => {
                    let Ok((axes, _)) = bim_core::element::linear_axes(l) else { continue };
                    Outline::Round([axes.x, axes.y, axes.z])
                }
                // (a bar is a line already, a pile has its mark, and what is round stays round)
                Shape::Linear(l) if !matches!(element.linear_kind(), Some(LinearKind::Pile | LinearKind::ReinforcingBar)) && !round(&l.profile) => {
                    let Ok((axes, _)) = bim_core::element::linear_axes(l) else { continue };
                    Outline::Box([axes.x, axes.y, axes.z])
                }
                Shape::Point(p) if element.cast_in.is_none() && !(plan && p.opening.is_some()) => {
                    let (sin, cos) = p.rotation.sin_cos();
                    Outline::Box([DVec3::new(cos, sin, 0.0), DVec3::new(-sin, cos, 0.0), DVec3::Z])
                }
                Shape::System(_) => {
                    let shift = model.origins.get(key.model as usize).map_or(DVec3::ZERO, |o| o.shift);
                    systems.push((id, element.id, shift));
                    continue;
                }
                _ => continue,
            };
            boxes.insert(id, ways);
        }
        if boxes.is_empty() && systems.is_empty() && read.is_empty() {
            return model;
        }
        let mut ids: Vec<u64> = boxes.keys().copied().chain(systems.iter().map(|s| s.0)).chain(read.keys().copied()).collect();
        ids.sort_unstable();
        ids.dedup();
        if let Some((_, _, kept)) = self.outlined_model.as_ref().filter(|(of, held, _)| *of == model.id && *held == ids) {
            return kept.clone();
        }
        boxes.extend(crate::drawing::outlined::ways(&model, &read));
        for (id, source, shift) in systems {
            if let std::collections::hash_map::Entry::Vacant(entry) = boxes.entry(id) {
                if let Some(band) = self.band_of(source, shift) {
                    entry.insert(band);
                }
            }
        }
        let made = Arc::new(crate::drawing::outlined::outlined(&model, &boxes));
        self.outlined_model = Some((model.id, ids, made.clone()));
        made
    }
}

impl App {
    /// The band system `id` is at LOD 200, `shift` from where it was modelled.
    fn band_of(&self, id: bim_core::ElementId, shift: DVec3) -> Option<Outline> {
        let model = &self.modeller.model;
        let (mut points, mut triangles): (Vec<Vec3>, Vec<u32>) = Default::default();
        // (a corner is shared by the faces that meet in it)
        let mut known: HashMap<[u32; 3], u32> = HashMap::new();
        for part in model.band(id).ok()? {
            let mesh = bim_core::mesh::Mesh::of(&part.solid).ok()?;
            let origin = model.grid.origin(part.tile) + shift;
            let at: Vec<u32> = mesh
                .positions
                .iter()
                .map(|p| {
                    let p = (origin + *p).as_vec3();
                    *known.entry(p.to_array().map(f32::to_bits)).or_insert_with(|| {
                        points.push(p);
                        points.len() as u32 - 1
                    })
                })
                .collect();
            triangles.extend(mesh.indices.iter().map(|&i| at[i as usize]));
        }
        (!triangles.is_empty()).then_some(Outline::Body(points, triangles))
    }
}

/// Whether a profile is a circle or a ring.
fn round(profile: &ProfileDef) -> bool {
    use bim_library::ProfileShape;
    matches!(profile, ProfileDef::Circle { .. } | ProfileDef::Catalogue { shape: ProfileShape::Circle { .. } | ProfileShape::Chs { .. }, .. })
}

/// Whether a profile is a round tube.
fn tube(profile: &ProfileDef) -> bool {
    matches!(profile, ProfileDef::Catalogue { shape: bim_library::ProfileShape::Chs { .. }, .. })
}
