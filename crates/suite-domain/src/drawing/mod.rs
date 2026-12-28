//! Drawings: what the model becomes on paper. Cuts, 2D primitives, hatching, sheets and
//! title blocks, without any interface.

pub mod primitives;
pub mod hatching;
pub mod sheet_layout;
pub mod title_block;
pub mod element_drawing;
pub mod substructure;
pub mod workshop;
pub mod workshop_views;
pub mod underlay;
pub mod raster;
pub mod typeface;
pub mod colour_fill;
pub mod bars;
pub mod signs;
pub mod shade;
pub mod outlined;
pub mod region_hatch;
pub mod view_look;

pub mod projection;
#[cfg(test)]
mod projection_trial;
pub use projection::*;
