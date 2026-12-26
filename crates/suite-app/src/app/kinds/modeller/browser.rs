use std::sync::Arc;

/// What a row of the project browser sends.
#[derive(Debug, Clone)]
pub enum BrowserMessage {
    /// A level (its path): open its floor plan, making one when it has none.
    Level(Arc<str>),
    /// A grid line of the modelled project (its index): pick it.
    Grid(usize),
    /// A kind of building component (its IFC class): select every modelled element of it.
    Class(&'static str),
    /// A space the walls close in (its place in the list): select it.
    Space(usize),
}
