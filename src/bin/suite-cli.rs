//! The commands of Open BIM Suite on the command line (`src/platform/cli.rs`, `docs/headless.md`).

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    open_3d_viewer::desktop::cli::main(std::env::args().skip(1));
}
