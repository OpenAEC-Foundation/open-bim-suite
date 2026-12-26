//! Open BIM Suite, the interface library (`ui`) and the 3D view (`view3d`): what the core of the
//! application draws with. They know nothing of its state, so a change there does not compile
//! them again.

// The layers below the interface; their short paths are used here as in the crates above.
pub use suite_domain::{surface_pattern, align, caps, cloud_color, cloud_detail, cloud_edit, cloud_ortho, cloud_register, cloud_stations, document, drawing, drawing2d, element_class, element_drawing, export, fields, hatching, ifcx_structure, ifcx_cards, loaders, model, phasing, raster, section, sheet_layout, signs, structural, typeface, underlay, views3d, scene, INTER_REGULAR, INTER_SEMIBOLD};
pub use suite_domain::{explode, frame_log, history, memory, selection, title_block, units};
#[cfg(not(target_arch = "wasm32"))]
pub use suite_domain::project_git;

pub mod ui;
pub mod view3d;
pub use ui::{b2, clip, i18n, icons, kept_canvas, pen, swipe, theme};
pub use view3d::{annotations, build_film, measure, view_cube, viewport};
