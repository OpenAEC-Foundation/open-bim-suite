use bim_core::{ElementId, Refusal};
use bim_library::{LinearRole, ProfileShape};

/// A type of the project's library that elements are made of, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeRef<'a> {
    BuildUp(&'a str),
    System(&'a str),
    Linear(&'a str),
    /// An object type: a door, a window, a stair, an object; it gives the size.
    Object(&'a str),
    /// A service type: a run of a duct, a pipe or a cable tray; it gives the size.
    Service(&'a str),
    /// A connection type: what is done where elements meet, with its sizes.
    Connection(&'a str),
}

/// How the elements of a model stand to a type: those made of it, and those of them that are
/// not as the type is now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Use {
    pub elements: Vec<ElementId>,
    pub stale: Vec<ElementId>,
}

/// What following a type did to its elements: those made again, and those the kernel refused,
/// each with why.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Followed {
    pub changed: Vec<ElementId>,
    pub refused: Vec<(ElementId, Refusal)>,
}

/// What ties a linear element to its type: the type's English name, which the element keeps as
/// its profile's designation; with the type's profile as it was when the tie was read.
#[derive(Debug, Clone, PartialEq)]
pub struct LinearLink {
    pub id: String,
    pub role: LinearRole,
    pub name: String,
    pub profile: ProfileShape,
}
