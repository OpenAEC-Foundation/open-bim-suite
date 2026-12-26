use glam::DVec2;

/// A wall as the spaces see it: its axis in plan and half its thickness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bound {
    pub a: DVec2,
    pub b: DVec2,
    pub half: f64,
    /// How far its layers reach from its axis: a wall that ends against its lining meets it.
    pub reach: f64,
}

/// A name given to a space: it stands at a point, and the space around that point on its level
/// carries it, however its walls move.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Room {
    pub level: Option<String>,
    pub at: [f64; 2],
    pub name: String,
}

/// The regions the walls of a level close in: the level (none for the walls on no level), the
/// height the first of its walls stands at, and the outlines.
pub type Regions = (Option<String>, f64, Vec<Vec<DVec2>>);
