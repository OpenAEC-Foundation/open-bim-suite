//! Faces kept flush: a face of an element that stays in the plane of a face of another one.

use crate::ElementId;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// A face of the element that has it, kept in the plane of a face of `to`. Each face is told by
/// its place in the list of its element's faces and the way it looks: once either looks another
/// way, the two are let be.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tie {
    pub to: ElementId,
    pub face: usize,
    pub normal: DVec3,
    pub to_face: usize,
    pub to_normal: DVec3,
}
