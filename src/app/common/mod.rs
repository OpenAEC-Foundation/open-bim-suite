//! Shared parts of the products: layers, levels, views, navigation, grids, undo, the project file and the IFC data.

pub(in crate::app) mod layers;
pub(in crate::app) mod levels;
pub(in crate::app) mod views;
pub(in crate::app) mod view_props;
pub(in crate::app) mod navigation;
pub mod walk;
pub(in crate::app) mod undo;
pub(in crate::app) mod bars;
pub(in crate::app) mod origin;
pub(in crate::app) mod origin_map;
pub(in crate::app) mod grids;
pub(in crate::app) mod caps;
pub mod fields;
pub(in crate::app) mod later;
pub(in crate::app) mod precut;
pub mod project_file;
pub(in crate::app) mod schedules;
pub(in crate::app) mod ifc;
pub(in crate::app) mod ifc_graph;
pub(in crate::app) mod structural;
pub(in crate::app) mod analysis_props;
