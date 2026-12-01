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

pub mod view3d;
pub mod scene;
pub mod ui;
pub mod platform;
pub use scene::align;
pub(crate) use view3d::annotations;
pub(crate) use ui::b2;
pub mod app;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::bench;
#[cfg(not(target_arch = "wasm32"))]
pub use platform::desktop;
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
pub mod collab;
pub use view3d::build_film;
pub mod document;
#[cfg(windows)]
pub(crate) use platform::dpi_drag;
pub mod drawing;
pub use drawing::primitives as drawing2d;
pub use drawing::raster;
pub use drawing::element_drawing;
pub use view3d::caps;
pub use scene::cloud_color;
pub use scene::fields;
pub use drawing::hatching;
pub use scene::phasing;
pub use scene::element_class;
pub(crate) use view3d::explode;
pub(crate) use platform::frame_log;
pub(crate) use ui::kept_canvas;
pub mod export;
pub(crate) use scene::history;
pub use ui::i18n;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::gpu;
pub(crate) use ui::icons;
pub use export::ifcx_structure;
pub mod loaders;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use platform::managed;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use remote::mcp;
pub(crate) use view3d::measure;
pub use scene::model;
#[cfg(all(feature = "planner", windows))]
pub(crate) use platform::planner_frame;
pub mod product;
mod remote;
pub use remote::link as remote_link;
pub(crate) use platform::resize_frame;
pub use view3d::section;
pub(crate) use scene::selection;
pub mod shell;
pub use drawing::sheet_layout;
pub(crate) use drawing::title_block;
pub mod structural;
pub(crate) use ui::clip;
pub(crate) use ui::swipe;
pub(crate) use ui::theme;
pub use drawing::typeface;
#[cfg(not(target_arch = "wasm32"))]
pub use remote::ui_control;
pub use drawing::underlay;
pub use view3d::views3d;
pub(crate) use scene::units;
pub(crate) use view3d::view_cube;
pub(crate) use view3d::viewport;
#[cfg(target_arch = "wasm32")]
pub(crate) use platform::host;
#[cfg(target_arch = "wasm32")]
pub use platform::web;

pub const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
pub const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

/// Writes RGBA8 pixels as a PNG file.
pub fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}
