//! MCP server for Open BIM Suite: lets an AI agent (Claude Code, Claude Desktop or any MCP
//! client) drive the viewer as a person would: open files, look around, show and hide layers,
//! find and select elements, cut with a section box or plane, measure and take screenshots.
//!
//! It speaks MCP over stdio (JSON-RPC, one message per line) and passes every tool call on to the
//! running viewer through its local control port (`remote/link.rs`). When no viewer runs it does
//! as the user chose in the app (`remote/choice.rs`), and starts one when nothing was chosen:
//! `O3V_VIEWER`, else the viewer next to this program. The tools and their handling are in
//! `mcp.rs`, which the viewer also serves over HTTP for the OpenAEC SuperCloud.
//!
//! Usage:
//!   open-3d-viewer-mcp                  (started by the MCP client)
//!   open-3d-viewer-mcp --prefixed       (tool names with the prefix viewer3d_, as in the SuperCloud;
//!                                        also with OPENAEC_BEHEERD=1 or O3V_MCP_PREFIX=1)
//!   open-3d-viewer-mcp --print-config   (the JSON to add it to an MCP client)
//!   open-3d-viewer-mcp --all-tools      (every command as a tool of its own, and not only
//!                                        command_list and command_run; also with O3V_MCP_ALL=1)
//!   open-3d-viewer-mcp --list-tools     (the tool definitions as JSON, with the prefix)

#[path = "../remote/link.rs"]
mod link;

#[path = "../remote/choice.rs"]
#[allow(dead_code)] // the app keeps the choice
mod choice;

#[path = "../remote/client.rs"]
mod client;

#[path = "../remote/mcp.rs"]
#[allow(dead_code)] // the HTTP endpoint is the viewer's
mod mcp;

use serde_json::{json, Value};
use std::time::Duration;

/// Tool names with the SuperCloud prefix: asked for, or in managed mode (OpenAEC Linux).
fn prefixed() -> bool {
    let on = |name| matches!(std::env::var(name).as_deref(), Ok("1"));
    std::env::args().any(|a| a == "--prefixed") || on("O3V_MCP_PREFIX") || on("OPENAEC_BEHEERD")
}

fn main() {
    if std::env::args().any(|a| a == "--print-config") {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let config = json!({ "mcpServers": { "open-3d-viewer": { "command": exe, "args": [] } } });
        println!("{}", serde_json::to_string_pretty(&config).unwrap_or_default());
        println!("\nClaude Code:  claude mcp add open-3d-viewer -- \"{exe}\"");
        return;
    }
    if std::env::args().any(|a| a == "--list-tools") {
        println!("{}", serde_json::to_string_pretty(&json!({ "tools": mcp::tool_list(mcp::Names::Prefixed) })).unwrap_or_default());
        return;
    }
    let names = if prefixed() {
        mcp::Names::Prefixed
    } else if std::env::args().any(|a| a == "--all-tools") || std::env::var("O3V_MCP_ALL").is_ok_and(|v| v == "1") {
        mcp::Names::Plain
    } else {
        mcp::Names::Commands
    };
    let mut viewer = client::Viewer::default();
    let mut call = |cmd: &str, args: &Value, timeout: Duration| viewer.call(cmd, args, timeout);
    mcp::over_stdio(names, &mut call);
}
