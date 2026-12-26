use bim_core::ElementId;
use glam::DVec3;

/// A drag of a floor's grip under way.
#[derive(Debug, Clone, PartialEq)]
pub struct SlabDrag {
    pub element: ElementId,
    pub handle: SlabHandle,
    /// Where the grip was when taken (scene coordinates).
    pub origin: DVec3,
    /// The way it goes, of length 1.
    pub axis: DVec3,
    /// How far it has gone along `axis` (metres).
    pub along: f64,
}

/// What a grip of a floor moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlabHandle {
    /// The edge from corner `i` of the outline to the next.
    Edge(usize),
    Top,
}
