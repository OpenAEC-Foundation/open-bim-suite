/// What the type selector of the right pane sends.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeSelectMessage {
    /// Its list opens or closes.
    Toggle,
    /// What is typed in its search.
    Search(String),
    /// The type picked (`None`: the generic one of a tool).
    Pick(Option<String>),
    /// The loose values of the selection made a type of the library.
    Make,
    /// The type of the selection copied under a new name, which the selection then holds.
    Duplicate,
    /// The type of the selection opened for editing.
    Edit,
    /// A field of the type of the selection typed over (its key and the value typed): a type of
    /// the document's marks is edited in the selector's block.
    Field(String, String),
    /// The type of the selection removed, where it can be.
    Delete,
    /// The link of a type of the project to the general library broken: the type is the
    /// project's own (its id).
    BreakLink(String),
    /// The link of a type restored: it takes the general library's version again (its id).
    RestoreLink(String),
    /// A type without a link linked to the type of a general library that is just as it (its id).
    LinkIdentical(String),
    /// The types that follow a general library made as the library has them now.
    RefreshLinks,
}
