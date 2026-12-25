//! Open BIM Suite without a window, driven over HTTP (`src/platform/server.rs` says how).

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    open_3d_viewer::desktop::server::main();
}
