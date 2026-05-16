# browser_mcp

Bundled local MCP server that gives Warp's AI agents (and any other MCP
client — Claude Code, Codex CLI, etc.) a headless Chromium browser as a tool.

> **Status:** implemented locally behind Warp's env-gated builtin MCP
> registration. See
> [`../../specs/browser-mcp/TECH.md`](../../specs/browser-mcp/TECH.md) for the
> design, rollout notes, and remaining settings-UI work.

## Why a bundled MCP server, not a built-in agent tool

Adding a built-in tool would require modifying the closed-source agent
backend and the external `warp_multi_agent_api` proto. An MCP server slots
into the existing `TemplatableMCPServerManager` with zero changes to either,
and works in non-Warp agents as a side benefit.

## Tool surface

`navigate`, `screenshot`, `click`, `type_text`, `eval_js`, `read_dom`,
`wait_for_selector`, `back`, `forward`, `reload`. See `src/tools.rs` for the
schemas.

`screenshot` returns native MCP image content plus a short text summary. Warp's
MCP result renderer collapses image payloads to saved temp-file markers instead
of dumping base64 into the terminal.

## Browser binary

The server requires a system Chrome/Chromium install. It does **not** bundle
one (would add ~250 MB to Warp's installer). Detection order:

1. `CHROME` environment variable.
2. `chromiumoxide`'s default platform-specific install paths.
3. Otherwise: error returned from the first browser tool call.

## Building

```bash
cargo build -p browser_mcp --release
# binary lands at target/release/warp-browser-mcp
```

## Warp builtin registration

Warp injects this server at startup only when explicitly enabled:

```bash
WARP_BUILTIN_BROWSER_MCP=1 \
WARP_BROWSER_MCP_BIN=/absolute/path/to/warp-browser-mcp \
warp
```

`WARP_BROWSER_MCP_BIN` is optional. Without it, Warp looks for a sibling
`warp-browser-mcp` binary next to the running app, then falls back to PATH.

## Registering with an MCP client

```jsonc
{
  "warp-browser": {
    "command": "/path/to/warp-browser-mcp",
    "args": []
  }
}
```
