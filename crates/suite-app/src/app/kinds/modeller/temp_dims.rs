use glam::{DVec2, DVec3};

/// What a temporary dimension's field says.
#[derive(Debug, Clone, PartialEq)]
pub enum TempDimMessage {
    Select(usize),
    /// Dimension `0` has this text typed in its field.
    Typed(usize, String),
    /// Enter: the value typed moves the wall.
    Apply(usize),
}

/// What a temporary dimension measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempDimKind {
    /// The distance from the wall, square to it, to a parallel wall or grid line.
    Distance,
    /// The wall's length, from its start to its end.
    Length,
    /// The wall's height, from its base to its top.
    Height,
    /// From the picked line of a curtain wall to the line or the edge before it, or (false) after it.
    Bay(bool),
}

/// A temporary dimension of the selected wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempDim {
    pub kind: TempDimKind,
    /// The middle of the wall's axis, at its base (scene coordinates).
    pub from: DVec3,
    /// The foot on the line it is measured to.
    pub to: DVec3,
    pub distance: f64,
    /// From the wall towards that line, in plan, of length 1.
    pub toward: DVec2,
}
