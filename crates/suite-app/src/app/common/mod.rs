//! Shared parts of the products: layers, levels, views, navigation, grids, undo, the project file and the IFC data.

pub mod layers;
pub mod frames;
pub mod levels;
pub mod views;
pub mod view_props;
pub mod navigation;
pub mod walk;
pub mod undo;
pub mod bars;
pub mod origin;
pub(crate) mod origin_map;
pub mod grids;
pub mod surface_patterns;
pub mod caps;
pub mod fields;
pub mod cloud_points;
pub(crate) mod later;
pub(crate) mod precut;
pub mod project_file;
pub mod schedules;
pub mod ifc;
pub(crate) mod ifc_graph;
pub mod ifc_cards;
pub mod structural;
pub(crate) mod analysis_props;
pub mod own_buildups;
