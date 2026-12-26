use crate::app::kinds::modeller::edit::Axis;
use bim_core::ElementId;
use glam::DVec3;
use std::sync::Arc;

/// A grab under way.
#[derive(Debug, Clone)]
pub struct ObjectGrab {
    pub elements: Vec<ElementId>,
    /// The model as it was when the grab began: every move is made from it.
    pub before: Arc<bim_core::Model>,
    /// Where the cursor was when it first came over the view (scene coordinates).
    pub origin: Option<DVec3>,
    /// How far the elements have gone.
    pub delta: DVec3,
    pub axis: Option<Axis>,
    /// The distance being typed.
    pub typed: String,
}
