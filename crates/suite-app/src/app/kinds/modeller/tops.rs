
/// What the properties' rows of a top send.
#[derive(Debug, Clone)]
pub enum TopMessage {
    /// The level the element stands on (its path).
    Base(String),
    /// The level the top reaches (its path), or none: a height of its own.
    Level(Option<String>),
    /// The offset above that level, as typed.
    Offset(String),
    OffsetDone,
}
