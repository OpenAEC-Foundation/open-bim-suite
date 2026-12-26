use bim_core::numbering::{Numbered, Rule};

/// A field of a numbering that is typed; with a number: of which direction or which part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberField {
    Name,
    Tolerance(usize),
    Text(usize),
    Keep(usize),
    Start(usize),
    Step(usize),
    Width(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum NumberingMessage {
    /// Open the numbering kept under this name, or a new one; without a name while one is open:
    /// close it.
    Open(Option<String>),
    Close,
    /// The rule is this now.
    Set(Box<Rule>),
    Typed(NumberField, String),
    Apply,
    /// Keep the rule with the project.
    Save,
    Delete,
}

/// What a numbering would give, and the marks that would occur more than once.
#[derive(Debug, Clone, Default)]
pub struct NumberingPreview {
    pub numbered: Vec<Numbered>,
    pub doubles: Vec<String>,
}

/// The numbering in the right pane.
#[derive(Debug, Clone, Default)]
pub struct NumberingUi {
    pub rule: Rule,
    /// The name it is kept under, when it is.
    pub saved: Option<String>,
    pub typing: Option<(NumberField, String)>,
    /// The classes of the elements it is for.
    pub classes: Vec<String>,
    pub preview: NumberingPreview,
    /// The scene and the selection the preview is of; none: it has to be worked out.
    pub key: Option<(u64, Vec<bim_core::ElementId>)>,
}
