# TECH: Bundled Browser MCP Server

> Status: **Browser MCP v1 implemented locally; pending review.** The crate is wired into the workspace, all 10 v1 tools are implemented end-to-end, the binary builds, and a live smoke test against `https://example.com` confirms navigation, DOM read, region screenshot, back, forward, and reload. App-side auto-registration is in via `app/src/ai/mcp/builtin.rs`, gated by `WARP_BUILTIN_BROWSER_MCP=1` until a settings UI lands. The screenshot viewer is implemented as `app/src/ai/mcp/screenshot_capture.rs`: the screenshot tool emits native MCP image content (so MCP-aware clients can render it inline), and Warp's MCP result panel persists images to `$TMPDIR/warp-browser-screenshots/` keyed by content hash and shows `[image: image/png, saved to <path>]` instead of dumping base64. Optional `WARP_BROWSER_MCP_AUTO_OPEN_SCREENSHOTS=1` auto-opens via `open(1)` on macOS. A dedicated settings toggle UI and multi-tab tools are still future work.

## Goal

Give Warp's agent the same kind of browser automation surface that Codex's Browser Use plugin provides: navigate, click, type, screenshot, evaluate JavaScript, read DOM, and move through browser history. Ship it as a bundled local MCP server so it works for any agent that speaks MCP — Warp's built-in agent, Claude Code, Codex CLI — without modifying the closed-source agent backend.

## Why MCP, not a built-in tool

A built-in agent tool would require:

1. Adding a variant to `AIAgentActionType` (`crates/ai/src/agent/action/mod.rs:33`).
2. Adding `api::ToolType::Browser` to `get_supported_tools()` (`app/src/ai/agent/api/impl.rs:153`).
3. Modifying the `warp_multi_agent_api` protobuf in the **external** repo `warpdotdev/warp-proto-apis`.
4. Modifying Warp's hosted agent backend so it knows the tool exists and routes calls back to the client.

Items 3 and 4 are out of reach for an open-source contributor — the proto and the backend are not in this repo. Even Warp maintainers would need a coordinated rollout.

The MCP path needs none of that. `app/src/ai/mcp/templatable_manager.rs` already discovers and dispatches MCP tools as `AIAgentActionType::CallMCPTool { server_id, name, input }`. A new MCP server slots in with zero changes to the agent protocol or the backend. Bonus: any non-Warp agent (Claude Code, Codex CLI) can use the same binary.

## Architecture

```
┌────────────────────────────────────────────────────────────┐
│ Warp app (agent loop)                                       │
│                                                             │
│  TemplatableMCPServerManager  ───▶  spawns local MCP server │
│  (app/src/ai/mcp/...)               via stdio jsonrpc       │
└──────────────────────────────────────────┬──────────────────┘
                                           │
                                           ▼
┌────────────────────────────────────────────────────────────┐
│ warp-browser-mcp  (crates/browser_mcp/src/main.rs)         │
│                                                             │
│  rmcp server  ──▶  BrowserSession  ──▶  chromiumoxide       │
│  (stdio)           (one CDP page,        (CDP client)       │
│                     reused across                            │
│                     tool calls)                              │
└──────────────────────────────────────────┬──────────────────┘
                                           │ CDP over WebSocket
                                           ▼
                            ┌───────────────────────────┐
                            │ Headless Chrome / Chromium│
                            │ (system-detected, not     │
                            │  bundled)                 │
                            └───────────────────────────┘
```

Two surfaces to design:

**Process model.** The MCP server is a separate process spawned by the manager over stdio. Long-running per Warp session. Holds one `chromiumoxide::Browser` and one default `Page` so consecutive tool calls share state (cookies, navigation history). Crashing the page does not crash Warp.

**Browser binary.** Detect a system Chrome/Chromium install via `chromiumoxide`'s default lookup (`CHROME` env var → standard install paths). The browser is launched lazily on the first browser tool call, so missing Chrome returns as a tool error rather than failing MCP initialization. **Do not bundle Chromium** — it would multiply Warp's installer size by ~250 MB.

## Tool surface

Mirror the Codex browser tool shape so agent prompts transfer. All tools are JSON-Schema typed via `rmcp::tool`.

| Tool | Inputs | Returns |
|------|--------|---------|
| `navigate` | `{ url, wait_until?: "load"\|"dom_content_loaded"\|"network_idle" }` | `{ url, title }` |
| `screenshot` | `{ full_page?: bool, format?: "png"\|"jpeg", quality?: u8, region?: {x,y,w,h} }` | native MCP image content + text summary |
| `click` | `{ selector }` or `{ x, y }` | `{ ok: true }` |
| `type_text` | `{ selector?, text, submit?: bool }` | `{ ok: true }` |
| `eval_js` | `{ expression }` | `{ result }` |
| `read_dom` | `{ selector?, max_chars?: usize }` | `{ html, text }` |
| `wait_for_selector` | `{ selector, timeout_ms?: u64 }` | `{ ok: bool }` |
| `back` / `forward` / `reload` | `{}` | `{ url }` |

Multi-tab tools (`list_tabs`, `new_tab`, `close_tab`, `switch_tab`) are not in
v1. The first implementation keeps a single CDP page per MCP session so cookies
and history persist without adding tab-management UX.

Wait-style operations use bounded timeouts where this server waits explicitly. Network requests are visible to the host machine — there is no built-in URL allowlist; that policy belongs in Warp's MCP permissions UI, not in this server.

## Crate layout

New crate at `crates/browser_mcp/` (snake_case to match siblings like `node_runtime`, `http_client`).

```
crates/browser_mcp/
├── Cargo.toml
├── README.md
└── src/
    ├── lib.rs        # public BrowserMcpServer struct + run()
    ├── main.rs       # binary entry: stdio rmcp server
    ├── cdp.rs        # BrowserSession wrapping chromiumoxide
    └── tools.rs      # rmcp tool implementations + schemas
```

The crate is included by the top-level `Cargo.toml` `members = ["crates/*", ...]`
workspace glob and builds as `cargo build -p browser_mcp`.

### Dependencies

| Crate | Version | License | Purpose |
|-------|---------|---------|---------|
| `chromiumoxide` | `0.9.1` | MIT | CDP client, async tokio |
| `rmcp` | already in workspace | MIT | MCP server impl |
| `tokio` | workspace | — | runtime |
| `serde`, `serde_json` | workspace | — | tool I/O |
| `base64` | workspace | — | screenshot encoding |
| `anyhow` | workspace | — | error plumbing |
| `tracing` | workspace | — | structured logs |

`chromiumoxide` is published on crates.io with MIT license — passes `deny.toml` allowlist. Pin an exact version to satisfy `bans.wildcards = "deny"`.

## Bundling + discovery

Two ways to ship.

**Phase 1 — standalone binary.** `cargo build -p browser_mcp` produces `warp-browser-mcp`. Users can register it in their MCP config like any other server:

```json
{
  "warp-browser": {
    "command": "warp-browser-mcp",
    "args": []
  }
}
```

This works today with any MCP client that can spawn stdio servers.

**Phase 2 — auto-bundled.** `app/src/ai/mcp/builtin.rs` injects `warp-browser` as a bundled server pointing at the binary shipped alongside Warp. It is currently env-gated with `WARP_BUILTIN_BROWSER_MCP=1`; replacing that gate with a settings toggle is still future work.

## Security

- Browser process is a child of the MCP server, killed on server exit.
- No network allowlist by default — the host machine already has unrestricted browsing. Document this in the README.
- `eval_js` is unrestricted by design (parity with Codex). Document the risk; the app's MCP permission prompt is the gate.
- No persisted user-data-dir by default (start ephemeral). Add `--profile-dir` flag for users who want logged-in sessions, with a warning.
- Never log tool inputs at info level — URLs and form text leak.

## Testing

- Unit tests cover CDP screenshot clipping, JPEG quality clamping, and history bounds.
- Manual live smoke currently drives the real binary over MCP stdio against `https://example.com`, then verifies DOM read, region screenshot, back, forward, and reload.
- A future integration test should spawn a tiny local HTTP server and drive the real binary against `http://127.0.0.1:<port>` behind a Chrome-available feature gate.
- Before review, run focused `cargo fmt -p browser_mcp`, `cargo test -p browser_mcp --lib`, `cargo check -p browser_mcp`, and the Warp-side MCP tests that cover builtin registration and screenshot capture.

## Rollout

1. **Implemented locally**: workspace crate, v1 tools, env-gated app auto-registration, screenshot result collapsing.
2. **Review follow-up**: add a Chrome-gated integration test and decide whether it belongs in normal CI or a manual check.
3. **Product follow-up**: replace `WARP_BUILTIN_BROWSER_MCP=1` with a settings toggle and permission copy.
4. **Later**: add multi-tab tools only if agent traces show the single-page model is insufficient.

## Open questions

- Should the server surface PDF rendering (`Page.printToPDF`)? Codex does not. Defer.
- Multi-tab UX: do agents actually use it, or just one tab? Survey existing Codex transcripts before building.
- Profile persistence for authenticated sites — yes, but with a clear opt-in. Out of scope for v1.
- Should we expose Chrome DevTools-protocol passthrough (`raw_cdp`) for power users? Defer; risks footguns.
