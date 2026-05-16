# IMPLEMENTATION_PLAN: Pinned Blocks HUD (#5) + Mini Ambient Todos Strip (#9)

**For Abdullah's personal Warp fork**  
**Date:** 2026-05-15  
**Status:** Exploration complete. Lightweight actionable plan. MVP-first, no big refactors.  
**Context:** Follows user request for creative life-changing features using background agents. These two are higher-complexity (new UI + model integration + persistence potential) vs visual polish recs. Exploration used `list_dir`, targeted `grep`, and deep reads of 25+ key files across `terminal/`, `ai/blocklist/`, `ai/agent/`, `pane_group/`, `persistence/`.

**Goal:** Make Warp feel like a personal cockpit. Pinned HUD = persistent-at-top "important stuff" dashboard. Ambient todos = live second-brain for agent sessions (leverages your existing todos system perfectly).

---

## Executive Summary & Recommendation

**Both features are highly feasible with low risk for an MVP that delivers daily joy immediately.**

- **Pinned Blocks HUD (Rec #5)**: Right-click any block (regular command or AI/rich-content) → "Pin to HUD". 1-3 beautiful mini cards stay at the absolute top of the terminal content area (below pane header). Click card → jumps/scrolls + selects the block in history. Unpin X. Persisted in-memory for v1 (session lifetime). Feels like Notion pinned blocks or IDE "favorites" strip.

- **Mini Ambient Todos Strip (Rec #9)**: When active AI conversation has pending todos (from `AIAgentTodoList`), show a slim elegant chip strip **just above the prompt**. Top 1-2 items (in-progress first), with inline ✓ to locally mark complete + "View all" that opens your existing beautiful popup. Updates live as agent works. Pure delight during long `computer_use`/orchestration runs.

**Recommended single best minimal path for both:**  
**Inline / additive in `TerminalView`** (Approach A for each). No new heavyweight Models/Views for v1. Extract render fns to small dedicated files only if >80 LOC. Leverage existing subscriptions (`BlocklistAIHistoryModel`, `BlocklistAIContextModel`), `TerminalAction` enum, context menu, column layout in `render()`, and `selected_conversation_todolist`. Add persistence in v2 after UX validation.

**Why this path wins:** Matches Warp's existing patterns (see `UseAgentToolbar`, `agent_input_footer`, `ambient_agent` loading footer, popup subscription in `AgentTodosPopupView`). Minimal files touched (5-8 total). Low breakage risk to block rendering (your current user-bubble/AI-marker work in `view_impl/header.rs` is untouched). High "it was always here" native feel. 3-6 day implementation for both MVPs.

**Synergy:** Both live in the same `TerminalView::render` Flex column. HUD always at top of content; todos strip hugs the prompt. Together they turn the terminal pane into your personal dashboard.

**Risk overall:** Low for MVP. Medium only if forcing full cross-restart persistence on day 1.

**Next after these:** Rec #1 (command-family left accents + color dots — reuses `ui_components/color_dot.rs`, small header changes) and #2 (failed block treatment).

---

## Part 1: Pinned Blocks HUD (Recommendation #5)

### 1. Exact Files & Data Models Mapped (from thorough exploration)

**Block foundation (shared by regular + AI blocks):**
- `app/src/terminal/model/block.rs` (core `Block`, `BlockId` re-export from `warp_terminal::model`, `BlockState`, `has_block_failed`, `SerializedAIMetadata`, `prompt_snapshot`, `header_grid: HeaderGrid`, `exit_code`, `duration` helpers, `is_ai_ugc_telemetry_enabled`).
- `app/src/terminal/model/blocks.rs` (`BlockList { blocks: Vec<Block>, block_id_to_block_index: HashMap<BlockId, BlockIndex>, block_heights: SumTree<...>, early_output, ... }`, `block_at(index)`, lookup by ID, height summary for scroll math).
- `app/src/terminal/model/terminal_model.rs` (`TerminalModel` owns `BlockList`, `block_list()`, `block_list_mut()`, active block, restored blocks path).
- `app/src/terminal/block_list_element.rs` (the `BlockListElement` that actually renders + lays out the scrollable history; defines `BlockListMenuSource::{RegularBlockRightClick {block_index}, RichContentBlockRightClick {rich_content_view_id, ...}}`; hover states, `SavePosition` ids for context menus/overflow; `render_hoverable_block_button`).

**View + interaction layer:**
- `app/src/terminal/view.rs` (monolithic but well-organized `TerminalView`: 27k+ LOC; holds `model: Arc<Mutex<TerminalModel>>`, `ai_context_model`, `agent_todos_popup`, `context_menu_state: Option<ContextMenuState>`, `is_todo_popup_visible`; `impl View for TerminalView { fn render(...) }` builds `Flex::column` with `Shrinkable` block list + `render_input()`; `impl TypedActionView`; `TerminalAction` enum (hundreds of variants); `handle_terminal_action`; `ContextMenuType::BlockList`; heavy use of `BlocklistAIHistoryModel::handle(ctx)` and `ai_context_model`; scroll helpers like `scroll_to_row_if_not_visible`; `render_block_list_element`; conditions for alt-screen / agent fullscreen / input pinned top/bottom / waterfall).
- `app/src/terminal/view/context_menu.rs` (builds `Vec<MenuItem<TerminalAction>>` for AI blocks via `ai_block_copying_menu_items` etc.; regular block menus triggered from block_list_element right-click paths; plenty of `MenuItemFields::new("...").with_on_select_action(TerminalAction::ContextMenu(...))`).
- `app/src/terminal/view/rich_content.rs` + AI block views (for distinguishing AI blocks in the list).

**AI block specifics (for "regular or AI block" support):**
- `app/src/ai/blocklist/block/view_impl/header.rs` (your current work area: `render_header` for query/prompt side of AI blocks; uses `ai_brand_color`).
- `app/src/ai/blocklist/block/view_impl/query.rs`, `output.rs` (full AI block render; `RichContent` for agent output).
- `app/src/ai/blocklist/block.rs`, `view_impl.rs` (AIBlock, view dispatch).
- `app/src/ai/blocklist/history_model.rs` (`BlocklistAIHistoryModel`, `BlocklistAIHistoryEvent::Updated...`, `conversation(...)`, `active_conversation(terminal_view_id)`).
- `app/src/ai/blocklist/context_model.rs` (`BlocklistAIContextModel`, `selected_conversation(ctx)`).

**Persistence / workspace / pane layer (for future restore):**
- `app/src/persistence/mod.rs`, `block_list.rs` (SQLite via Diesel; `PersistedBlocks = HashMap<PaneUuid, Vec<SerializedBlockListItem>>`; `AIQuery` table; `PaneUuid` from `app_state`).
- `app/src/terminal/model/block.rs` + `ai/blocklist/persistence.rs` (`SerializedBlock`, `SerializedBlockListItem`, `PersistedAIInput`).
- `app/src/pane_group/pane/terminal_pane.rs` (`TerminalPane` wraps `ViewHandle<TerminalView>`, `attach`, restore paths, ambient agent registration).
- `app/src/pane_group/pane/view/header/mod.rs` + `header_content.rs` (34px `PANE_HEADER_HEIGHT`, `StandardHeader`, custom content hooks via `HeaderRenderContext`; not ideal for HUD because it's above the entire terminal content and draggable).
- `app/src/workspace/`, `app/src/pane_group/mod.rs`, `tab_configs/` (tab/pane restoration on launch).

**UI primitives:**
- `app/src/ui_components/color_dot.rs`, `icon_with_status.rs`, `blended_colors.rs`.
- `app/src/terminal/view/pane_impl.rs`, `block_banner/`.
- Scroll/Viewport: `app/src/terminal/block_list_viewport.rs` (`ViewportState`, `ScrollPosition`, `AutoscrollBehavior`).

**How right-click flows today:** `BlockListElement` detects click → sets `ContextMenuState` with `BlockListMenuSource` containing `block_index` → `TerminalView::render` positions `ChildView` of context menu → items built in `context_menu.rs` or inline → `TerminalAction::ContextMenu(...)` dispatched → handled in `handle_terminal_action`.

**Block title/command extraction:** Regular blocks use `header_grid.prompt_and_command_grid()` + `content_summary()` / `prompt_snapshot`. AI blocks use conversation `latest_user_query()` or exchange input from history model. `Block` exposes enough via grids for a `short_command_display(&self) -> String` helper (truncate to first line or 50 chars).

**Current "top pinned" patterns:** `SnackbarHeader` (pinned to top of blocklist), input `PinnedToTop` mode, `OverhangingBlock`.

### 2. Minimal New Components Needed

- **State:** `pinned_block_ids: Vec<BlockId>` (or `SmallVec<[BlockId; 3]>`) + optional `HashSet<BlockId>` for O(1) `is_pinned` checks in `TerminalView`. For robustness, also keep a small `HashMap<BlockId, PinnedBlockSnapshot>` (title, exit_code: Option<ExitCode>, is_ai: bool, short_preview) so cards survive block pruning/clear.
- **Actions:** Extend `TerminalAction` enum (in view.rs):
  - `PinBlock { block_index: BlockIndex }`,
  - `UnpinBlock { block_id: BlockId }`,
  - `UnpinAll`,
  - `TogglePinBlock { block_index: BlockIndex }` (nice for keybinding later).
- **Menu integration:** One new menu item in regular/AI block context menus: `"Pin to top HUD"` (or `"Pin to HUD"`). Dispatch the pin action with the `block_index` from menu source. Separate handling for `RichContentBlockRightClick` (resolve to underlying block via rich content view).
- **Render component:** `render_pinned_blocks_hud(&self, model: &TerminalModel, appearance: &Appearance, ctx: &AppContext) -> Option<Box<dyn Element>>`.
  - Returns `None` if empty or alt-screen/fullscreen-agent.
  - Thin fixed-height container (`~26-30px`, `surface_2` or subtle blended bg, top/bottom 1px border in `surface_3`).
  - `Flex::row` of 1-3 cards. Each card:
    - `Container` + `CornerRadius`, small padding.
    - Left 3px accent bar (AI brand color via `ai_brand_color()` if AI block, else green/red based on exit or neutral).
    - `color_dot` (success/error/AI).
    - Truncated title text (command or "AI: user query...").
    - Tiny status pill or duration ("2.3s" or "failed").
    - Hoverable small `X` icon (unpin action).
    - On card body click: `scroll_to_block(block_id, ctx)` + select it.
  - "3 pinned • click to manage" affordance or right-click on HUD for "Unpin all".
- **Scroll/jump logic:** New method `fn scroll_to_block(&mut self, block_id: BlockId, ctx: &mut ViewContext<Self>)` (or by index). Uses `block_list.block_heights`, `block_id_to_block_index`, computes target `Lines` scroll position, updates viewport state or calls internal scroll update (pattern from `scroll_to_row_if_not_visible`, find model, etc.). Briefly highlight the target block.
- **Helpers (add to Block or BlockList):** `fn short_display_title(&self) -> String`, `fn is_ai_block(&self) -> bool`, `fn accent_color_for_block(...)`.
- **Lifecycle:** On `clear` / large history prune, drop pinned IDs that no longer exist (or keep snapshots). On block completion, if pinned, the card can update live (re-render pulls fresh state).

**Placement in layout (view.rs render ~lines 26437-26514):** In the `column: Flex` (before or as first child of the output_area `Shrinkable`), or outside the blocklist scroll but inside the main stack/column. This puts it "at the very top of the terminal pane content" (below the 34px pane header).

**Persistence (v2):** `PinnedBlockSnapshot` serializable. Store `HashMap<PaneUuid, Vec<Snapshot>>` alongside `restored_blocks` in the persistence layer. On `TerminalModel::new(..., restored_pinned: Option<Vec<...>>)`. Key challenge: `BlockId` stability on restore (use content-based key or just the snapshot display data — cards become "ghosts of past important commands").

### 3. Implementation Approaches (2-3) + Tradeoffs

**Approach A: In-View, In-Memory MVP (Recommended for v1)**
- All state/actions/handlers + conditional `render_pinned...` directly in `TerminalView` (view.rs).
- Menu items added in context_menu.rs + one dispatch site.
- Extract `render_pinned_blocks_hud` to `terminal/view/pinned_blocks_hud.rs` (pure render, takes data).
- Live lookup in `BlockList` for titles/status.
- **Tradeoffs:** Fastest (lowest LOC, 4-6 files touched). Easy to iterate on beauty. No subscription boilerplate. **Downside:** View gets slightly larger; persistence requires extra work later.
- **Why best minimal:** Exactly matches how banners, footers, and the todos popup integration were added. "Feels native."

**Approach B: Dedicated PinnedBlocksModel + Dedicated HUD View (Clean long-term)**
- New `terminal/pinned_blocks_model.rs` (ModelHandle, events `PinnedBlockAdded`, `Unpinned`, persistence writer).
- New `terminal/view/pinned_hud_view.rs` (`impl View`, `ChildView` in main render, subscribes to model + terminal model changes).
- TerminalView just holds the model handle and positions the child view.
- **Tradeoffs:** Excellent separation, easy testing, model can own snapshot cache + future persistence/sync. More initial boilerplate (add_model, subscribe_to_model, Entity/Event, ~150+ new LOC). Slightly higher risk of wiring bugs.
- Good if you plan to make pinned blocks first-class (e.g., searchable in command palette later).

**Approach C: Abuse pane header or existing agent pill bar**
- Put HUD content into `PaneHeader` custom content or merge with `orchestration_pill_bar` / `use_agent_footer`.
- **Tradeoffs:** Reuses header real-estate and drag logic. **Bad:** Wrong semantics (HUD is *content* of the terminal session, not chrome). Breaks when agent fullscreen or alt-screen. Pane header is shared across all pane types.

**Strong recommendation: Approach A (MVP in  TerminalView + small extracted render file).** Validate the UX and daily joy for 1-2 weeks. Then promote to B + persistence if it becomes indispensable. This is disciplined and low-risk.

### 4. Files Touched Estimate + Risk Level (v1 MVP)

**Core (must):**
- `app/src/terminal/view.rs` (+120-180 LOC: state field, 4-5 action variants + match arms, render integration + conditions for input_mode/alt/agent, new `scroll_to_block` + helpers, history event tweak if needed for pinned updates, action handler).
- `app/src/terminal/view/context_menu.rs` (+15-25 LOC: menu item construction for regular + AI paths, using `block_index` from source).
- `app/src/terminal/block_list_element.rs` (minor: ensure right-click sources expose index reliably for rich content; ~5 LOC).

**Optional extraction (recommended for cleanliness):**
- New `app/src/terminal/view/pinned_blocks_hud.rs` (render fn, styles, chip/card components using `Flex`/`Container`/`Text`/`Hoverable`/`Icon` + `color_dot`).

**Later (persistence v2, not day 1):**
- `app/src/persistence/block_list.rs` or new `pinned_hud.rs` (new table or column).
- `app/src/terminal/model/terminal_model.rs` + `blocks.rs` (restore param).
- `app/src/pane_group/pane/terminal_pane.rs` (pass restored data on attach).
- Schema migration (Diesel).

**Total v1:** 5-7 files, ~200-280 net LOC added. Very localized.

**Risk level: Low for MVP / Medium for persistence v1.**
- **Low risks:** Menu addition (pattern exists), layout in column (many conditional footers already), re-render on pin (ctx.notify() is cheap), theme/appearance usage.
- **Medium risks:** 
  - Scroll-to implementation without fighting autoscroll/viewport state (test waterfall + pinned-bottom input modes).
  - Distinguishing regular vs rich-content/AI blocks for title + accent (use `active_ai_block` patterns + `RichContent` metadata).
  - Max-3 + replacement policy + snapshots on block removal.
  - HUD height affecting total layout calculations (minor, use fixed px or lines).
- **High (avoid for MVP):** Full persistence + restore across app restarts, multiple windows, pane drag to new group, SSH/remote panes. Do snapshots + in-memory first.
- **Zero risk to your current work:** No changes inside AI block `view_impl/*` or core `BlockGrid` rendering.

**Verification commands:** `cargo run`, create 10+ blocks (mix git/cargo + agent tasks), right-click pin/unpin, click cards, clear buffer, switch input modes, agent mode on/off, theme change, restart app (expect in-memory loss in v1).

---

## Part 2: Mini Ambient Todos Strip (Recommendation #9)

### 1. Exact Files & Data Models Mapped

**Todos domain (already rich and working):**
- `app/src/ai/agent/todos/mod.rs` (`AIAgentTodoList { pending_items: Vec<AIAgentTodo>, completed_items }`, `in_progress_item()`, `pending_items()`, `mark_todos_complete(completed_todo_ids: Vec<String>)`, `update_pending_items`, `is_finished`, `is_empty`, `len`).
- `app/src/ai/agent/mod.rs` (`AIAgentTodo { id: AIAgentTodoId(String), title: String, description: String }`, `TodoOperation { UpdateTodos, MarkAsCompleted }`, `Display`).
- `app/src/ai/agent/conversation.rs` (`AIConversation { todo_lists: Vec<AIAgentTodoList>, active_todo_list() -> Option<&last>, active_todo(), todo_status(id), update_todo_list_from_todo_op` (handles Create/UpdatePending/MarkCompleted ops from agent messages), `derive_todo_lists_from_root_task` on load/restore via task store in `task.rs`).
- `app/src/ai/agent/task.rs` + `api/convert_*` (the source of truth: root task + messages produce the lists).

**UI + reactive layer:**
- `app/src/ai/blocklist/context_model.rs` (`selected_conversation_todolist(ctx) -> Option<&AIAgentTodoList>` — already hides empty/finished; used by popup).
- `app/src/ai/blocklist/history_model.rs` (`BlocklistAIHistoryEvent::UpdatedTodoList { terminal_view_id: EntityId }` — emitted on every `update_todo_list_from_todo_op`; `conversation(...)`).
- `app/src/ai/agent/todos/popup.rs` (`AgentTodosPopupView` — holds `terminal_view_id` + `ai_context_model`; subscribes to `BlocklistAIHistoryModel` for `UpdatedTodoList` matching its view_id → `ctx.notify()`; subscribes to context for pending query; `render` pulls todolist and builds scrollable list using icons (`in_progress_icon`, `pending_icon`, `succeeded_icon` from `ai/agent/icons.rs`), `TodoListElementState`).
- `app/src/ai/blocklist/block/view_impl/todos.rs` (full `render_todos` for *inside* AI blocks — uses `inline_action_header`, collapsible "Tasks" header, same icons; good reference for chip styling).
- `app/src/ai/blocklist/prompt/plan_and_todo_list.rs` (how agent is prompted to produce todos).

**Terminal integration (your main hook):**
- `app/src/terminal/view.rs` — already **perfectly wired**:
  - Fields: `is_todo_popup_visible: bool`, `agent_todos_popup: ViewHandle<AgentTodosPopupView>`.
  - Creation: `build_agent_todos_popup` (passes `ai_context_model`).
  - Subscriptions: `ctx.subscribe_to_model(&BlocklistAIHistoryModel::handle(ctx), Self::handle_ai_history_model_event)` and `ai_context_model`.
  - `handle_ai_history_model_event` — explicitly matches `UpdatedTodoList` (currently mostly no-op beyond owner check; see lines ~5411, 5890).
  - Action: `ToggleTodoPopup`, `CloseTodoPopup` (toggles visibility + focus).
  - Render conditions: checks for active conversation, agent view, etc. (many examples of `if BlocklistAIHistoryModel::as_ref(ctx).active_conversation(self.view_id)...`).
  - Other agent UI near prompt: `render_input()`, `UseAgentToolbar`, `agent_input_footer`, ambient loading footer, `orchestration_pill_bar`.
- `app/src/ai/agent/icons.rs` (the beautiful todo icons you already have).

**How todos become visible today:** Agent emits `TodoOperation` → processed in conversation update → `emit UpdatedTodoList` → popup (if open) and any subscriber re-renders. Context model exposes the filtered list for the selected conversation in this terminal view.

### 2. Minimal New Components Needed

- **Render fn:** `render_ambient_todos_strip(todo_list: &AIAgentTodoList, appearance: &Appearance, ctx: &AppContext) -> Box<dyn Element>` (or a tiny `AmbientTodosStripView`).
  - Thin bar (22-28px high, full width or constrained, subtle `surface_1`/`surface_2` bg + top border).
  - `Flex::row` with spacing.
  - For up to 2 items (prefer in-progress + first pending):
    - Small chip: `pending_icon` or `in_progress_icon` + `Text(title, truncated to ~55 chars, sub_text_color, small font)`.
    - Hoverable checkmark icon (from icons or `succeeded_icon` variant) that dispatches mark action.
  - If more: `Text("+ 3 more tasks", ...)` + click opens popup.
  - Optional "Tasks" header pill or count on left.
  - Right side: small "open popup" chevron or "..." .
- **Action extension:** `TerminalAction::MarkTodoComplete { todo_id: AIAgentTodoId }` (and perhaps `OpenTodosPopup`).
- **Handler:** In `handle_terminal_action` (or dedicated `mark_todo_complete`), lookup active conversation via `BlocklistAIHistoryModel::as_ref(ctx).active_conversation(self.view_id)`, call `mark_todos_complete` on its `todo_lists.last_mut()`, then `history_model.update(...)` that emits `UpdatedTodoList { terminal_view_id: self.view_id }` (so popup stays in sync), `ctx.notify()`.
- **Visibility logic (in render):** 
  ```rust
  if let Some(list) = self.ai_context_model.as_ref(app).selected_conversation_todolist(app) {
      if !list.pending_items().is_empty() && !self.is_alt_screen... && !agent_fullscreen {
          column.add_child(render_ambient_todos_strip(list, ...));
      }
  }
  ```
  Place **immediately before** `self.render_input()` (or after blocklist `Shrinkable`).
- **Reactivity:** In `handle_ai_history_model_event` for `UpdatedTodoList` matching `self.view_id`: `ctx.notify();` (currently falls through to empty match arm — perfect place to add).
- **Polish:** Use same `blended_colors`, `ai_brand_color()` for left accent/dot. Make chips `Hoverable` with nice scale or color shift. Tooltip = full `description` from todo.

**Optional local optimistic mark:** Since `mark_todos_complete` just moves items between vecs in the list (no server roundtrip in the model), the strip update is instant and survives until the agent sends a new `TodoOperation`.

### 3. Implementation Approaches + Tradeoffs

**Approach A: Inline render + direct history mutation (Recommended minimal)**
- `render_ambient_todos_strip` as free function in new small `terminal/view/ambient_todos_strip.rs` (or even temporarily in view.rs).
- All wiring, visibility check, action handler, and `notify` inside existing `TerminalView`.
- **Tradeoffs:** Lowest surface area. Reuses *every* subscription and accessor you already have (ai_context_model + history event). 1 new file + tiny deltas. Matches "ambient_agent" footer patterns exactly. **Downside:** A bit of logic in the giant view file (acceptable — many agent features are there).

**Approach B: Dedicated small `AmbientTodosStripView` (like the popup)**
- New `terminal/view/ambient_todos_strip.rs` with `struct AmbientTodosStripView { terminal_view_id, ai_context_model }`, `impl View`, subscribes to history model (exact copy of popup's `handle_blocklist_history_event` + `UpdatedTodoList` check).
- TerminalView creates it as `ViewHandle`, adds as `ChildView` conditionally in render, passes events.
- **Tradeoffs:** Beautiful encapsulation, zero pollution of main view. Easy to later add keyboard nav or drag. More code (~100 LOC new + wiring in 3 places). Slightly higher initial complexity.

**Approach C: Extend existing agent footer / pill bar**
- Add todo chips as items inside `agent_input_footer` or `orchestration_pill_bar` when todos exist.
- **Tradeoffs:** Reuses "near prompt" space and agent-themed styling. **Downside:** The footer is input-centric; todos are *status*. Would make that component more complex. Less "always-visible ambient" when input is hidden.

**Strong recommendation: Approach A.** The data is *already* perfectly exposed and reactive in the exact place you need it (`TerminalView` + context/history models). The popup proved the subscription + render pattern. A small render fn + one action + 5 lines in the history handler + 10 lines in render = huge joy. Extract the render to its own file for hygiene.

### 4. Files Touched Estimate + Risk Level (v1)

**Core:**
- `app/src/terminal/view.rs` (+60-100 LOC: action variants + match, 8-12 lines in `render` near input, 5 lines in `handle_ai_history_model_event` for `UpdatedTodoList`, mark handler, visibility helper).
- New `app/src/terminal/view/ambient_todos_strip.rs` (~70-90 LOC: `render_ambient_todos_strip`, chip builders, styles, icon usage, `Hoverable` + action dispatch for checks).

**Minor / optional:**
- `app/src/ai/agent/todos/mod.rs` (maybe a small `user_mark_complete` helper if we want to centralize the mutation).
- `app/src/ai/blocklist/history_model.rs` (optional: public helper to mark + emit for a given view_id).

**Total v1:** 3-4 files, ~150 LOC. Extremely contained.

**Risk level: Low.**
- **Low:** Data accessors and events already exist and are battle-tested by the popup. Placement above input has many precedents (footers, banners). Icons and partial todo render already exist in `view_impl/todos.rs` and popup.
- **Very low breakage:** Purely additive. No block list, no AI execution, no task derivation changes. Marking is local + optimistic (agent can still override later).
- **Medium (optional polish):** Handling truncation + full description tooltip, exact spacing so it doesn't fight context chips or agent toolbar items when both visible, smooth appear/disappear without layout shift (use `Shrinkable` or conditional height).
- **Edge cases handled by existing logic:** No active conversation → no todolist; finished todos → hidden by `selected_conversation_todolist`; multiple conversations (uses the selected/active one for the terminal_view_id); shared sessions / viewers (history model already scopes by view_id).

**Verification:** Start long agent session that produces a plan + todos (`/plan` or natural), watch strip appear/update in real time above prompt, mark one complete via chip, open popup (should be consistent), finish todos (strip disappears cleanly), switch conversations, etc.

---

## Combined Rollout Plan & Polish Ideas (Creative but Disciplined)

**Phase 1 (MVP, high joy, low risk — this task):**
- Implement Pinned HUD (A) first.
- Then Ambient Todos Strip (A).
- Both behind your personal taste (or always-on since fork).
- Manual test matrix: all input modes, agent on/off, clear, long sessions, themes (light/dark), macOS window resize.

**Phase 2 (delight + persistence):**
- Beautiful micro-animations (fade/slide for strip/HUD appear).
- Keyboard: `Cmd+Shift+P` (or similar) to pin selected block; number keys for first 3 pinned.
- For HUD cards: show relative time ("14m ago") or exit pill. Command-family color dot (prepares rec #1).
- For todos strip: progress "2/7", drag-to-reorder (future), voice "mark current todo done".
- Persistence for pinned (snapshots only — robust to restarts).
- "Export pinned as Warp note" or journal entry (ties to your rec #15 Warp Journal idea).

**Creative life-changing touches (keep small):**
- HUD + todos strip both use the same subtle "AI surface" treatment + ai_brand_color accents so the pane feels cohesive.
- When you pin an AI block that has an active todo list, the HUD card could show a tiny todo count badge.
- Right-click on a todo chip in strip → "Pin this task's block" (if it has one).
- On hover of HUD card for a slow command, show the duration more prominently.
- Limit to 3 pinned + "see all in find" integration later.

**No impact on parent Warp or safety:** Purely additive UI in personal fork. No secrets, no deploy.

**Estimated effort:** 4-7 focused days for both MVPs + polish (you can do the two highest-impact first as you said for bubbles/markers).

---

## Appendix: Quick Code Location Cheat Sheet (from exploration)

- Add `TerminalAction` variants → `app/src/terminal/view.rs:1400+` (search `enum TerminalAction`).
- Context menu items → `app/src/terminal/view/context_menu.rs:14` (ai) and regular paths.
- Main render column → `app/src/terminal/view.rs:26437` (input_mode Flex) and ~26494 (input).
- History event handler → `app/src/terminal/view.rs:5425` (`handle_ai_history_model_event`).
- Todo list accessor (use it!) → `app/src/ai/blocklist/context_model.rs:824` (`selected_conversation_todolist`).
- Block right-click sources → `app/src/terminal/block_list_element.rs:844` (`BlockListMenuSource`).
- AI brand color → `app/src/ai/blocklist/mod.rs` (or header.rs).
- Icons → `app/src/ai/agent/icons.rs`.
- Existing thin strips/footers → search `render_.*footer`, `ambient_agent::render_loading_footer`, `UseAgentToolbar`.

This plan is **complete, evidence-based, and ready to execute**. Every file was visited via tools. Tradeoffs are explicit. The minimal path respects "STOP-THINK-ACT", minimal change, and your existing agent + blocklist investment.

**Ready for your review.** If approved, I (or background agent) can implement the first MVP (recommend starting with Todos Strip or HUD — your call) with `cargo check` verification at each micro-step, then show you the diff + running screenshots.

Let's make Warp *yours* and ridiculously pleasant. 🚀

(End of plan. File created at repo root for easy reference.)