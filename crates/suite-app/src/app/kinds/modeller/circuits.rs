use bim_core::ElementId;

/// A field of the circuits that is being typed in; one of a circuit by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitField {
    Watts,
    Name(u16),
    Amps(u16),
    /// What lies in a cable tray.
    Cables,
}

#[derive(Debug, Clone)]
pub enum CircuitMessage {
    Typed(CircuitField, String),
    /// Takes over what was typed.
    Apply,
    /// The board that feeds the appliances selected, on its first circuit; none: nothing does.
    Board(Option<ElementId>),
    /// The circuit of that board.
    Number(u16),
    /// A circuit more on the board selected; one less.
    Add,
    Remove(u16),
    ThreePhase(u16, bool),
    /// Selects what is on a circuit of the board selected.
    Select(u16),
    /// Makes the schedule of the circuits of the board selected.
    Schedule,
}
