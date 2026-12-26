use crate::document::LevelError;
use std::sync::Arc;

/// What the form of a level sends.
#[derive(Debug, Clone)]
pub enum LevelEditMessage {
    /// Open the form of the level at this path.
    Open(Arc<str>),
    Name(String),
    Elevation(String),
    Apply,
    Cancel,
}

/// The form of a level being edited, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelEdit {
    /// The level's path.
    pub level: String,
    pub name: String,
    pub elevation: String,
    /// Why the last Apply was refused.
    pub error: Option<LevelEditError>,
}

/// Why a level could not be changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LevelEditError {
    Level(LevelError),
    /// An element of the level cannot be made at the new elevation.
    Element(bim_core::Refusal),
}
