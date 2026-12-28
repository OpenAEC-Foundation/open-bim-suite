//! The MCP server of Open BIM Suite under the name it had before the suite had a command line:
//! `suite-cli mcp` (`src/platform/cli.rs`, `docs/headless.md`). An assistant that was given this
//! program keeps working; `suite-cli connect` is how one is connected now.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use open_3d_viewer::desktop::cli;
        cli::main(cli::as_before(std::env::args().skip(1)));
    }
}
