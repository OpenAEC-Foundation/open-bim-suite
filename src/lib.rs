//! Open BIM Suite: a 3D model viewer for AEC files, in Rust (iced + wgpu).
//!
//! One code base for two targets:
//! - the desktop app (`src/main.rs`, [`desktop`]): command line, native window, file dialogs,
//!   screenshots, benchmarks and remote control for AI agents (the MCP server, `mcp.rs`, over
//!   stdio from `open-3d-viewer-mcp` or over HTTP from the viewer itself in the SuperCloud);
//! - the web app (`trunk build`, [`web`]): the same UI in the browser on WebGPU, with files
//!   opened through the browser.
//!
//! Independent reader crates provide format support; the desktop build includes Revit.

// The core of the application lives in a crate of its own; its old paths stay valid here.
pub use suite_app::{ui, view3d, product};
// The layers below the interface live in a crate of their own, so a change in the interface
// does not compile them again. Their old paths stay valid here.
pub use suite_domain::{align, caps, cloud_color, document, drawing, drawing2d, element_class, element_drawing, export, fields, hatching, ifcx_structure, loaders, model, phasing, raster, section, sheet_layout, structural, typeface, underlay, views3d, scene, INTER_REGULAR, INTER_SEMIBOLD};
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use suite_domain::{explode, frame_log, history, selection, title_block, units};
#[cfg(test)]
mod structural_tests;
pub mod platform;
pub(crate) use view3d::annotations;
pub(crate) use ui::b2;
pub mod app;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::bench;
#[cfg(not(target_arch = "wasm32"))]
pub use platform::desktop;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub use suite_validator::collab;
pub use view3d::build_film;
#[cfg(windows)]
pub(crate) use platform::dpi_drag;
pub use ui::i18n;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::gpu;
pub(crate) use ui::icons;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::managed;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use remote::mcp;
pub(crate) use view3d::measure;
#[cfg(all(feature = "planner", windows))]
pub(crate) use platform::planner_frame;
mod remote;
pub use remote::link as remote_link;
pub(crate) use platform::resize_frame;
pub mod shell;
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use ui::kept_canvas;
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use ui::clip;
pub(crate) use ui::swipe;
pub(crate) use ui::theme;
#[cfg(not(target_arch = "wasm32"))]
pub use remote::ui_control;
pub(crate) use view3d::view_cube;
pub(crate) use view3d::viewport;
#[cfg(target_arch = "wasm32")]
pub(crate) use platform::host;
#[cfg(target_arch = "wasm32")]
pub use platform::web;


/// Writes RGBA8 pixels as a PNG file.
pub fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}
