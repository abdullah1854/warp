# Personal Warp OSS Fork — Features Reference

Branch: `personal/warp-oss-edition`
Last updated: 2026-05-16

This is the canonical reference for visual/behavioral additions on this fork beyond upstream Warp. Read this before changing anything in the directories below.

## Visual / DNA

- **Command-family left accent bar** — `block_list_element.rs::command_family_accent_color`. 3px low-opacity left bar colored by command family: git/gh/tig=cyan, cargo/rustc=red, docker/podman=blue, kubectl/helm/k9s=magenta, npm/pnpm/yarn/node=yellow, python/pip/poetry=green, go=cyan, aws/gcloud/terraform=blue, ssh/scp/rsync=yellow, ls/find/grep/rg=green.
- **Failed-block treatment** — `block_list_element.rs::draw_block_background`. 12% red wash + 6.5px error-red left accent + hover "↻ Retry" pill that dispatches `ReinputCommandBlock(BlockIndex)`.
- **AI vs Human bubble distinction** —
  - User: `view_impl/query.rs` — 5px `theme.accent()` left bar (human color, not magenta), `theme.surface_2` bg, bold "YOU" label.
  - Agent: `view_impl/output.rs::render_agent_label` — pill with 12% AI-accent bg, 55% AI-accent border, bold "Agent" + bold "AI RESPONSE" helper + state pill.

## Personal Cockpit

- **Pinned Blocks HUD** — `view.rs::PinnedBlockSnapshot`, `view/pinned_blocks_hud.rs`. Right-click block → "Pin to HUD" → up to 3 cards at top of terminal output. Each card: 3px family-color accent, color dot, title, exit/AI indicator, relative time, hover X to unpin. Click body to jump to live block. Cards persist across app restart per pane (SQLite `terminal_panes.pinned_blocks` JSON); restored cards become "ghosts" (no-op on click if block pruned).
- **Mini Ambient Todos Strip** — `view.rs::render_ambient_todos_strip`. Read-only `Todos: a / b / c +N` chip above input when the active AI conversation has pending todos. Auto-hidden in alt-screen / fullscreen agent.
- **Quick-Command Chips** — `input/terminal.rs::QUICK_COMMAND_CHIP_GROUPS`. Always-visible row of grouped chip shortcuts above the input editor. Click → replaces buffer with the command.

## AI Agent Polish

- **Agent Mood Pill** — `view_impl/output.rs::compute_agent_mood`. 5 states: Planning, Executing, Waiting (for user), Reviewing, Summarizing. Heuristic from output messages + conversation status. Visible only on in-progress AI blocks — historical responses stay clean.
- **`/summarize-session` slash command** — `controller/slash_command.rs::SessionSummary`. Builds full pane transcript (last 40 completed blocks; each output head-2/3 + tail-1/3 truncated to ~1100 chars) and feeds it via `AIAgentContext::SelectedText` attachment + a structured journal-markdown prompt.
- **Multi-agent transcript classifier** — `cli_agent_sessions/codex_output.rs::classify_cli_agent_output_line`. Generalized from Codex-only to multiple CLI agents (currently Codex + Claude Code). Recognizes Claude markers (`Claude Code`, Opus/Sonnet/Haiku, `✻ ✢ ✶`, `/remote-control`, `bypass permissions`). Stronger marker widths (5px user/response, 3px system) + opacity (≥95%) for clearer scan.

## Persistence

- Pinned snapshots column added to `terminal_panes` table — migration `crates/persistence/migrations/2026-05-16-153000_add_pinned_blocks_to_terminal_panes/`. JSON `HashMap<BlockId, PinnedBlockSnapshot>` per pane uuid.

## Reference Files

- Plan: `docs/personal-fork/IMPLEMENTATION_PLAN_pinned_hud_and_ambient_todos.md`
- Branch history: `git log personal/warp-oss-edition --oneline`
- AskUserQuestion patterns + Action enum: `app/src/terminal/view/action.rs`
