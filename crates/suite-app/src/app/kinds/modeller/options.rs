use std::path::PathBuf;

/// A field of a design option that is typed in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionField {
    Name,
    Group,
}

/// What the design options and variants in the explorer and the right pane send.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionsMessage {
    /// Show the design options and variants in the right pane, or no longer.
    Show(bool),
    /// The name typed for a new option, and its group.
    NewOptionName(String),
    NewOptionGroup(String),
    /// Add the option typed.
    AddOption,
    /// The name typed for a new variant.
    NewVariantName(String),
    /// Add the variant typed (it builds the options shown now).
    AddVariant,
    /// A field of an option (its id) typed, and the typing done.
    Typed(String, OptionField, String),
    TypedDone,
    /// Remove an option: one with elements asks first what becomes of them.
    DeleteOption(String),
    /// The option asked about (its id) is removed: its elements go into the base (`true`) or are
    /// removed with it.
    ConfirmDelete(String, bool),
    /// The question about the option's elements is dropped.
    CancelDelete,
    /// New elements go into this option (none: the base).
    Edit(Option<String>),
    /// Show this variant (none: the base alone).
    Activate(Option<String>),
    /// Build an option (its id) in a variant (its name), or no longer.
    InVariant(String, String, bool),
    /// Remove a variant.
    DeleteVariant(String),
    /// Put the selected elements in this option (none: back in the base).
    AssignSelected(Option<String>),
    /// The selected base elements are taken away by this option (its id), or no longer.
    RemoveSelected(String, bool),
    /// The option (its id) takes away no base element any more.
    RestoreAll(String),
    /// Keep the project in Git, or no longer.
    Git(bool),
    /// A save of a project kept in Git is done.
    Saved(Result<DesignSaved, String>),
}

/// A save of a project kept in Git: its base file, how long it took, how many files were written
/// (an unchanged one is not), and what came of the commit: its message, none when nothing changed,
/// or why it could not be made.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignSaved {
    pub path: PathBuf,
    pub seconds: f32,
    pub written: usize,
    /// What the save changed, as the commit says it.
    pub message: String,
    pub commit: Result<Option<String>, String>,
}

/// What the panel of the design options holds besides the options themselves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionsUi {
    /// The panel is shown in the right pane.
    pub shown: bool,
    pub new_option: String,
    pub new_group: String,
    pub new_variant: String,
    /// The field of an option being typed: the option, the field, the text.
    pub typing: Option<(String, OptionField, String)>,
    /// What Git said last (a problem, or the last commit).
    pub git_note: Option<String>,
    /// The project's versions in Git, newest first.
    pub history: Vec<bim_docs::git::Commit>,
    /// Why the last change of the options was refused.
    pub refusal: Option<bim_core::options::OptionsRefusal>,
    /// The project shown is a variant's or an option's file put together with what it imports: it
    /// is looked at, not saved over.
    pub composed: bool,
    /// The file that variant is (what its tab is named after, and what a save does not go over).
    pub viewed: Option<PathBuf>,
    /// The option whose removal waits for what becomes of its elements (its id).
    pub deleting: Option<String>,
}
