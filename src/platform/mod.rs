//! The platform layer: the desktop and web entry points and what binds the app to a window.

#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(target_arch = "wasm32")]
pub(crate) mod host;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod gpu;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod managed;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod bench;
#[cfg(windows)]
pub(crate) mod dpi_drag;
pub(crate) mod resize_frame;
pub(crate) mod frame_log;
#[cfg(all(feature = "planner", windows))]
pub(crate) mod planner_frame;
