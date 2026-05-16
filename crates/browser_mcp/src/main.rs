//! Binary entry: `warp-browser-mcp`.
//!
//! Spawns the bundled MCP browser server on stdio so it can be registered as
//! an MCP server by Warp, Claude Code, Codex CLI, or any other MCP client.
//!
//! Logs are written to stderr — stdout is reserved for the MCP framing.

use browser_mcp::{run_stdio_server, BrowserConfig};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warp_browser_mcp=info".into()),
        )
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .init();

    run_stdio_server(BrowserConfig::default()).await
}
