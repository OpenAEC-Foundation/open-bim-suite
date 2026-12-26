use bim_core::ElementId;
use std::sync::Arc;

/// What a row of the explorer sends.
#[derive(Debug, Clone, PartialEq)]
pub enum ExplorerMessage {
    /// Open or close the branch of this key.
    Toggle(String),
    /// Select these elements in place of the selection.
    Select(Vec<ElementId>),
    /// Scene-local ids are valid for just this display of a file.
    SourceElements { scene: u64, ids: Arc<[u64]> },
    /// Open the floor plan of the level at this path.
    Level(Arc<str>),
    /// Pick this grid line of the modelled project.
    Grid(usize),
    /// Open this view (a plan, a section, a 3D view).
    View(Arc<str>),
    /// Open this sheet.
    Sheet(Arc<str>),
    /// Show the model in 3D.
    Model3d,
    /// The project row: nothing is selected, and the project's panel shows in the right pane.
    Project,
    /// Of the design options and variants.
    Options(crate::app::kinds::modeller::options::OptionsMessage),
    /// Of a group of the model.
    Group(GroupMessage),
    /// Pick this area reinforcement of this slab.
    Area(ElementId, usize),
    /// Of the numbering of the elements.
    Numbering(crate::app::kinds::modeller::numbering::NumberingMessage),
}

/// What the properties of a group send.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupMessage {
    /// A name (or with `mark` the mark of an assembly) being typed for the group `id`.
    Typed { id: u64, mark: bool, text: String },
    /// Enter: what was typed is the group's name or mark.
    Done,
    /// The group is an assembly, or a plain group again.
    Assembly(u64, bool),
    /// Its origin is put elsewhere by the next click, or (with the second) back at its middle.
    MoveOrigin(u64),
    ResetOrigin(u64),
}
