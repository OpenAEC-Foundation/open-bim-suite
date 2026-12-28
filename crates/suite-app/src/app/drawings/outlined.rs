//! What a view at LOD 200 draws of the modelled beams and objects: a box each (see
//! `crate::drawing::outlined`). The model with the boxes in it is kept, for the views that show
//! the same elements so.

use crate::app::App;
use crate::hatching::{Look, Whole};
use crate::model::Model;
use bim_core::{LinearKind, ProfileDef, Shape};
use glam::DVec3;
use std::collections::HashMap;
use std::sync::Arc;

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
        let Some(shown) = self.modeller.shown else { return model };
        let mut boxes = HashMap::new();
        for &(id, _, _) in model.layers.iter().flat_map(|l| &l.elements) {
            if boxes.contains_key(&id) || !at_200(id) {
                continue;
            }
            let key = model.element_key(id);
            if self.models.get(key.model as usize).is_none_or(|entry| entry.model.id != shown) {
                continue;
            }
            let Some(element) = self.modeller.model.get(bim_core::ElementId(key.source)) else { continue };
            let ways = match &element.shape {
                // (a bar is a line already, a pile has its mark, and what is round stays round)
                Shape::Linear(l) if !matches!(element.linear_kind(), Some(LinearKind::Pile | LinearKind::ReinforcingBar)) && !round(&l.profile) => {
                    let Ok((axes, _)) = bim_core::element::linear_axes(l) else { continue };
                    [axes.x, axes.y, axes.z]
                }
                Shape::Point(p) if element.cast_in.is_none() && !(plan && p.opening.is_some()) => {
                    let (sin, cos) = p.rotation.sin_cos();
                    [DVec3::new(cos, sin, 0.0), DVec3::new(-sin, cos, 0.0), DVec3::Z]
                }
                _ => continue,
            };
            boxes.insert(id, ways);
        }
        if boxes.is_empty() {
            return model;
        }
        let mut ids: Vec<u64> = boxes.keys().copied().collect();
        ids.sort_unstable();
        if let Some((_, _, kept)) = self.outlined_model.as_ref().filter(|(of, held, _)| *of == model.id && *held == ids) {
            return kept.clone();
        }
        let made = Arc::new(crate::drawing::outlined::outlined(&model, &boxes));
        self.outlined_model = Some((model.id, ids, made.clone()));
        made
    }
}

/// Whether a profile is a circle or a ring.
fn round(profile: &ProfileDef) -> bool {
    use bim_library::ProfileShape;
    matches!(profile, ProfileDef::Circle { .. } | ProfileDef::Catalogue { shape: ProfileShape::Circle { .. } | ProfileShape::Chs { .. }, .. })
}
