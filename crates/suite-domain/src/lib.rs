//! Open BIM Suite below the interface: the scene, the document, drawings, and the readers and
//! writers of file formats. The app crate (`open-3d-viewer`) builds its window on this; a change
//! there does not compile this crate again.

pub mod document;
pub mod drawing;
pub mod export;
pub mod frame_log;
pub mod loaders;
pub mod memory;
#[cfg(not(target_arch = "wasm32"))]
pub mod managed;
#[cfg(not(target_arch = "wasm32"))]
pub mod project_git;
pub mod scene;
pub mod structural;
pub mod view3d;

// The short paths the modules use among themselves.
pub use drawing::{element_drawing, hatching, primitives as drawing2d, raster, sheet_layout, signs, title_block, typeface, underlay};
pub use export::ifcx_structure;
pub use export::ifcx_cards;
pub use scene::{finish, surface_pattern, align, cloud_color, cloud_detail, cloud_edit, cloud_ortho, cloud_register, cloud_stations, element_class, fields, history, model, phasing, selection, units};
pub use view3d::{camera, caps, explode, section, views3d};
pub use bim_projection::parallel;

pub const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
pub const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
