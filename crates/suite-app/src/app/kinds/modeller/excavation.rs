#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigField {
    Ground,
    Room,
    Batter,
}

/// The height of the ground, the room to work and the batter (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DigSizes(pub f64, pub f64, pub f64);

impl Default for DigSizes {
    fn default() -> Self {
        Self(0.0, 0.5, 1.0)
    }
}

/// How the pit of a floor below the ground is dug.
#[derive(Debug, Clone)]
pub enum DigMessage {
    Typed(DigField, String),
    Apply,
}
