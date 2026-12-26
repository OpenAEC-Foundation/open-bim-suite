//! The readers of the file formats Open BIM Suite opens, apart from its own IFCX and IFC: each
//! turns a file into the layers of a model. A crate of its own, which nothing but the program
//! itself builds on: a change in a reader compiles this crate and the last step, not the interface.

// The paths the readers use among themselves and to the layers below.
pub use suite_domain::*;

pub mod loaders;
pub use loaders::install;

#[cfg(test)]
mod saved_models;
