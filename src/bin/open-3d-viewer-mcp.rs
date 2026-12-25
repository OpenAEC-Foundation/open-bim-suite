//! The MCP server of Open BIM Suite under the name it had before the suite had a command line:
//! `suite-cli mcp` (`src/platform/cli.rs`, `docs/headless.md`). An assistant that was given this
//! program keeps working; `suite-cli connect` is how one is connected now.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // (what this program took before: every tool by its own name is no more)
        let args: Vec<String> = std::env::args().skip(1).filter(|a| !matches!(a.as_str(), "--prefixed" | "--all-tools")).collect();
        let what = if args.iter().any(|a| a == "--print-config") { "connect" } else { "mcp" };
        open_3d_viewer::desktop::cli::main(std::iter::once(what.to_string()).chain(args.into_iter().filter(|a| a != "--print-config" && a != "--list-tools")));
    }
}
