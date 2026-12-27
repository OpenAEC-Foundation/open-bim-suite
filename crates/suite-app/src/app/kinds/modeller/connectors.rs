use bim_library::joint::Material;
use openaec_ui::Language;

/// The list of connectors of the catalogue: whether it is open and what it shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConnectorPick {
    pub open: bool,
    /// The words it is searched with.
    pub typed: String,
    /// For how many members it shows them, and of what: as chosen (none of them for all), or
    /// as what is selected has it.
    pub members: Option<Option<u8>>,
    pub of: Option<Option<Material>>,
    /// The connector picked (its key) that waits for its members to be selected.
    pub wanted: Option<String>,
    /// Whether it shows those too that are not for what is selected.
    pub misfits: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectorMessage {
    /// Opens the list, or closes it.
    Open(bool),
    Typed(String),
    /// Show those for so many members, or for any number.
    Members(Option<u8>),
    /// Show those of a material, or of all.
    Of(Option<Material>),
    /// Show those that are not for what is selected too, or not.
    Misfits(bool),
    /// The connector with this key: of the members selected, or kept until they are. Named in
    /// the language of the interface.
    Pick(String, Language),
    /// The other of the two members of the connector selected runs through.
    Turn,
}
