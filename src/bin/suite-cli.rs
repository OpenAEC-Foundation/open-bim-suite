//! The commands of Open BIM Suite on the command line (`src/platform/cli.rs`, `docs/headless.md`).

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use open_3d_viewer::desktop::cli;
        cli::main(cli::by_name(std::env::args()).unwrap_or_else(|| std::env::args().skip(1).collect()));
    }
}
