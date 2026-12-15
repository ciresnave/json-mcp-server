// SPDX-License-Identifier: MIT OR Apache-2.0
use clap::Parser;
use json_mcp_server::json_tools::JsonToolsHandler;
use mcpant::backend::BackendServer;
use std::fs::OpenOptions;
use std::sync::Arc;

mod debug_log;

use debug_log::Logged;

#[derive(Parser)]
#[command(
    name = "json-mcp-server",
    about = "A Model Context Protocol server for JSON file operations",
    version = env!("CARGO_PKG_VERSION")
)]
struct Args {
    #[arg(short, long, default_value = "off")]
    log_level: String,
}

// One thread: requests are then run one at a time, in the order they arrive.
#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let _args = Args::parse();

    // stdout carries only the protocol; anything else must go to stderr.
    let server = BackendServer::new(JsonToolsHandler::new())
        .with_server_info("json-mcp-server", env!("CARGO_PKG_VERSION"));

    // Opt-in MCP message tracing: set MCP_DEBUG_LOG to a file path.
    let log = std::env::var_os("MCP_DEBUG_LOG")
        .and_then(|path| OpenOptions::new().create(true).append(true).open(path).ok());

    let served = match log {
        Some(log) => {
            let log = Arc::new(log);
            server
                .serve_io(
                    Logged::new(tokio::io::stdin(), Arc::clone(&log), "INCOMING"),
                    Logged::new(tokio::io::stdout(), log, "OUTGOING"),
                )
                .await
        }
        None => server.serve_stdio().await,
    };
    served.map_err(|e| anyhow::anyhow!("{e}"))
}
