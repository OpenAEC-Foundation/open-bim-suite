//! Shared parts of the products: layers, levels, views, navigation, grids, undo, the project file and the IFC data.

pub mod layers;
pub mod levels;
pub mod views;
pub mod view_props;
pub mod navigation;
pub mod walk;
pub mod undo;
pub mod bars;
pub mod origin;
pub(in crate::app) mod origin_map;
pub mod grids;
pub mod caps;
pub mod fields;
pub mod later;
pub mod precut;
pub mod project_file;
pub mod schedules;
pub mod ifc;
pub mod ifc_graph;
pub mod structural;
pub(in crate::app) mod analysis_props;
