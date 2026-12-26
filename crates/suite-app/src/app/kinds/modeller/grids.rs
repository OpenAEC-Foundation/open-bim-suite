use glam::DVec2;

/// A message of the series field of the picked grid line.
#[derive(Debug, Clone, PartialEq)]
pub enum SeriesMessage {
    /// The plus: opens the field, or closes it.
    Toggle,
    Typed(String),
    /// Enter or Create: the lines are added.
    Create,
}

/// The picked grid lines being dragged: which (of the modelled project), the grid lines as they
/// were when the drag began, and where on the work plane it began.
#[derive(Debug, Clone, PartialEq)]
pub struct GridDrag {
    /// The one the drag took hold of: it is the one that lands on a wall's line.
    pub held: usize,
    /// The grid lines that follow (the locked ones among the picked are not here).
    pub indices: Vec<(usize, usize)>,
    pub preview: std::collections::HashMap<usize, bim_core::GridDef>,
    /// All the grid lines picked, locked or not: they stay picked while the others follow.
    pub picked: Vec<usize>,
    pub before: Vec<bim_core::GridDef>,
    pub origin: DVec2,
    /// Which end (0: start, 1: end) the drag took by its bubble: then only that end moves, along
    /// its line, and every grid line picked follows by the same distance. `None`: the lines move.
    pub end: Option<usize>,
}
