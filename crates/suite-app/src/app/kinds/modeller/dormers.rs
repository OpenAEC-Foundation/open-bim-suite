#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DormerField {
    Width,
    Height,
}

/// How wide a dormer is outside, and how high its front (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DormerSize(pub f64, pub f64);

impl Default for DormerSize {
    fn default() -> Self {
        Self(3.0, 1.75)
    }
}

/// The dormers on a sloping roof.
#[derive(Debug, Clone)]
pub enum DormerMessage {
    /// The clicks that follow place dormers, or do so no more.
    Place,
    Typed(DormerField, String),
    Apply,
}
