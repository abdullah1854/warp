# TECH: Fix First-Frame Rendering Corruption for TUI Apps

> Status: **PR 1 implemented locally** (Cause A — sync-output wakeup dedup). PR 2 (Cause B — eager Nerd Font preload) and PR 3 (Cause C — defer wakeup until block-finish settles) are spec'd here for follow-up.

## Symptom

When a TUI app emits a synchronized welcome frame (Claude Code's banner is the canonical case, but any Ink/Bubbletea/blessed app shows the same glitch), Warp paints a corrupted first frame:

- Box-drawing characters (`╭─╮│╯╰`) wrap mid-token; right-edge content overflows the frame.
- Embedded pixel-art glyphs render as solid black tofu blocks.
- A second redraw ~16 ms later paints cleanly.

The bug is reproducible per-startup. Tracked at the OSS repo as #9365 (mid-stream variant), #1940 (box-drawing variant), #7200 (Ink CLI flicker variant).

## Three independent root causes

The visible glitch is the union of three races. Each is independently fixable; the user-visible artifact is gone only when all three land. They are listed in priority order (highest impact first).

### Cause A — Sync-output wakeup double-fire

**File:** `app/src/terminal/local_tty/event_loop.rs:271`

```rust
if bytes_processed > state.parser.sync_output_buffer_len().unwrap_or(0) {
    self.event_listener.send_wakeup_event();
}
```

Sequence when Claude Code's banner arrives as one PTY read containing `\e[?2026h…\e[?2026l`:

1. `Processor::parse_bytes` → `parse_bytes_internal` walks the buffer.
2. Bytes accumulate in `SyncOutputState::Active::buffer`.
3. The closing `\e[?2026l` triggers `finish_sync_output()` inline (`ansi/mod.rs:530`).
4. `finish_sync_output` calls `parse_bytes_internal` to replay the buffered frame, then `handler.unset_mode(SyncOutput)` which fires `send_wakeup_event` via `terminal_model.rs:2667`.
5. Control returns to the original `parse_bytes` caller.
6. **The guard at `event_loop.rs:271` evaluates with `sync_output_buffer_len() == None`** (state was just deactivated). `unwrap_or(0)` → `bytes_processed > 0` is true → **a second `send_wakeup_event` fires**.

Two wakeups land within the 16.67 ms throttle window (`view.rs:645`, 60 fps). The throttler coalesces them — but the first wakeup may schedule a paint before the grid finished settling from `on_finish_byte_processing`. Result: partial first-frame render.

**Fix:** thread a `sync_output_just_flushed` flag through `Processor` so the event loop can suppress the redundant wakeup. Reset the flag on every public `parse_bytes` entry, set it inside `finish_sync_output`, expose a getter. The wakeup fires only when bytes outside the (still active or never opened) sync frame were processed.

This is implemented in PR 1 below.

### Cause B — Hack Nerd Font is loaded over the network on first PUA encounter

**Files:** `app/src/font_fallback.rs:106` (PUA-range → `HACK_NERD_FONT` mapping) and `crates/warpui_core/src/fonts/external_fallback.rs:87` (`request_fallback_font_for_char`).

`HACK_NERD_FONT` is declared as an `ExternalFontFamily` whose URL is built via `url_for_font("hack-nerd-font", "HackNerdFont-Regular.ttf")` — an actual HTTP fetch from the Warp server, not a bundled asset. Until the fetch completes, `glyph_for_char` returns `None` for every PUA codepoint (U+E000–U+F8FF and supplementary blocks), and the renderer paints an empty cell that looks like a solid block in the user's screenshot.

The fetch path is:

1. Frame 1: terminal paints, hits `\u{e0b0}`, calls `glyph_for_char` with fallback → `None`.
2. The renderer pushes a request into `requested_fallback_families`.
3. End of `paint()` calls `ctx.load_requested_fallback_families(window_id)` → `app.rs:3466` → spawns an async `join_all` of HTTP fetches.
4. Async fetch completes (typically 100–500 ms over fresh DNS), font bytes load into the cache, affected glyph/layout cache entries are cleared, `redraw_requested = true`.
5. Frame 2 paints, glyph hits, tofu disappears.

**Fix:** prefetch `HACK_NERD_FONT` (and a representative PUA codepoint of every other external fallback family) at app boot, before the first terminal renders. By the time a TUI emits a PUA glyph, the font is already cached. Implement as a one-call `prewarm_external_fallback_fonts()` invoked from app initialization next to existing font setup.

Alternative: bundle Hack Nerd Font as a `rust-embed` asset (workspace already depends on `rust-embed = "8.7.0"`). This trades ~3 MB of binary size for offline reliability and zero first-paint latency.

Choose prewarm for v1; revisit bundling if telemetry shows the prewarm fetch races a TUI's banner render. Out of scope for PR 1.

### Cause C — Block paint races `GridHandler::finish()`

**Files:** `app/src/terminal/view.rs:3539` (throttled wakeup loop) and `app/src/terminal/view.rs:10194` (`BlockCompleted` notify).

The wakeup loop fires `handle_terminal_wakeup` at up to 60 fps from a `throttle(WAKEUP_THROTTLE_PERIOD, wakeups_rx)` stream. `handle_terminal_wakeup` calls `ctx.notify()`, scheduling a full re-paint. PTY-thread parsing runs concurrently with main-thread painting; the only synchronization is the `FairMutex<Terminal>` taken inside the parse loop and re-acquired by the painter.

When a sync frame closes mid-batch:

- The grid is fully written by `parse_bytes_internal`.
- `on_finish_byte_processing` runs at the end of the batch (`terminal_model.rs:3106`), calling `truncate_to_cursor_rows`, `reset_trailing_cells_in_cursor_row`, and (under `MaximizeFlatStorage`) the flat-storage flush.
- Between Cause A's redundant wakeup firing and `on_finish_byte_processing` completing, the painter may grab the lock and paint a grid that still has trailing cursor-row cells from the partial state.

Frame 2, triggered by `BlockCompleted` (`view.rs:10194`), happens after `GridHandler::finished = true` is set inside `finish()`. By then the grid is settled and the paint is correct.

**Fix:** introduce a `grid_settled` flag on `GridHandler` that is `false` while a batch is mid-`parse_bytes` and `true` when `on_finish_byte_processing` completes. The painter skips paints (or paints a stable snapshot) while `grid_settled` is false. Defer to PR 3 — careful work because the lock interaction is subtle and the wakeup throttle interacts with selection / scroll latency.

Cause A in isolation is sufficient to eliminate the worst of the visible drift in many cases, because the redundant wakeup is the only one that races `on_finish_byte_processing`. PR 3 is hardening against the inherent multi-thread paint race that exists even without Cause A.

## PR 1 — implementation summary (this PR)

Files changed (3):

- `app/src/terminal/model/ansi/mod.rs` — add `sync_output_just_flushed: bool` to `ProcessorState` (default `false`); reset to `false` at the top of `parse_bytes`; set to `true` inside `finish_sync_output` after the `unset_mode` call. Expose `pub fn sync_output_just_flushed(&self) -> bool`.

- `app/src/terminal/local_tty/event_loop.rs` — change the guard at line 271 to skip the wakeup when `sync_output_just_flushed()` is `true`. Comment why.

- `specs/tui-first-frame-corruption/TECH.md` — this file.

No new dependencies, no public API breakage outside the `Processor` type (which is private to `app/`). Behaviour change is observable only in the wakeup-event count for synchronized-output frames; existing tests in `terminal_model_test.rs::test_synchronized_output_*` continue to pass because they exercise the byte-stream splitter, not the wakeup count.

## Verification

- `cargo check -p warp` (the `app/` crate is published as `warp`)
- `cargo clippy -p warp --all-targets --tests -- -D warnings`
- `cargo nextest run -p warp model::ansi` (or `cargo test -p warp model::ansi` if nextest unavailable)
- Manual: rebuild Warp, launch Claude Code in a fresh window, observe the welcome banner renders cleanly on first paint. Repeat with `lazygit`, `btop`, `nvim` to confirm no regression on apps that already worked.

## Out of scope for PR 1 / open follow-ups

1. **Cause B** — eager `request_fallback_font_for_char` for representative PUA codepoints at app boot. Or bundle Hack Nerd Font.
2. **Cause C** — `grid_settled` flag on `GridHandler`; painter skips paints while `false`.
3. **Test coverage** — golden-frame fixture for Claude Code's banner sequence using the existing `PtyRecorder` mechanism (`app/src/terminal/recorder.rs`). Today there is *zero* TUI rendering test in the workspace.
4. **Issue #1940** — pixel-perfect box-drawing rendering. Independent of these three causes; affects every frame even when settled. Belongs in a renderer-side patch under `app/src/terminal/grid_renderer.rs`.
