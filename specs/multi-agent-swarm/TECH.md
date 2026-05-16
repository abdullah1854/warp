# Multi-Agent Swarm Technical Spec

## Context

`PRODUCT.md` defines Swarm as a first-class command center for coordinating multiple specialized agents. The current repo already has most of the runtime contract for this. The implementation should make those primitives user-facing instead of inventing a separate orchestration backend.

Relevant current code:

- `crates/ai/src/agent/action/mod.rs:148` defines `AIAgentActionType::StartAgent`, including name, prompt, execution mode, and lifecycle subscriptions.
- `crates/ai/src/agent/action/mod.rs:156` defines `AIAgentActionType::SendMessageToAgent` for directed agent messaging.
- `crates/ai/src/agent/action/mod.rs:173` defines local and remote `StartAgentExecutionMode`.
- `app/src/settings/ai.rs:1360` defines the user-facing orchestration setting, and `app/src/settings/ai.rs:1639` gates it behind AI enablement and `FeatureFlag::Orchestration`.
- `app/src/ai/agent/api/impl.rs:215` exposes `StartAgent`/`StartAgentV2` and `SendMessageToAgent` only when orchestration is enabled.
- `app/src/ai/blocklist/action_model/execute/start_agent.rs:37` groups the data needed to create a child agent, and `app/src/ai/blocklist/action_model/execute/start_agent.rs:366` emits `StartAgentExecutorEvent::CreateAgent`.
- `app/src/ai/blocklist/action_model/execute/start_agent.rs:46` tracks one pending start action at a time because StartAgent actions currently execute serially.
- `app/src/ai/blocklist/action_model/execute/send_message.rs:59` sends messages through the server API under OrchestrationV2 and falls back to local `OrchestrationEventService` for v1.
- `app/src/pane_group/child_agent.rs:69` creates hidden child-agent conversations and propagates profile/model settings from the parent pane.
- `app/src/pane_group/mod.rs:887` maps child conversation IDs to hidden pane IDs, and `app/src/pane_group/mod.rs:3928` creates hidden terminal panes that do not disturb the visible layout.
- `app/src/pane_group/mod.rs:3010` rebuilds hidden child-agent panes on startup using the parent-child conversation index.
- `app/src/pane_group/pane/terminal_pane.rs:1118` handles `Event::StartAgentConversation` for legacy local, local harness, and remote child agents.
- `app/src/pane_group/pane/terminal_pane.rs:1109` reveals a hidden child pane when a `RevealChildAgent` event arrives.
- `app/src/ai/blocklist/history_model.rs:247` stores `children_by_parent`, and `app/src/ai/blocklist/history_model.rs:394` creates child conversations with parent links and agent names.
- `app/src/ai/agent/conversation.rs:213` stores parent agent ID, display name, local parent conversation ID, remote-child marker, and event cursor state on `AIConversation`.
- `app/src/ai/blocklist/orchestration_event_streamer.rs:79` owns OrchestrationV2 SSE delivery, watched run IDs, cursors, and delivery confirmation.
- `app/src/ai/blocklist/agent_view/child_agent_status_card.rs:25` already renders child-agent status rows and reveal actions above the agent message bar.
- `app/src/ai/blocklist/controller/slash_command.rs:24` is the AI-query slash command extension point.
- `app/src/ai/blocklist/controller.rs:170` builds request inputs and supports tool overrides; `RequestInput::with_supported_tools` at `app/src/ai/blocklist/controller.rs:236` can constrain a request when needed.

The important existing limitation is that the current child-agent model is tool-driven by the coordinator agent. It does not have a separate persisted "swarm" aggregate. Child status can be derived from `children_by_parent`, but first-class Swarm UX needs a small amount of launch and display state so the command center can distinguish a deliberate swarm from any ordinary agent that happened to start one child.

## Proposed Changes

### 1. Add a first-class Swarm launch path without changing the agent protocol

Add a Swarm entry point that creates or reuses an Agent Mode command center conversation, then sends a coordinator request that instructs the model to plan and coordinate workers using the existing `StartAgent` and `SendMessageToAgent` tools.

Preferred first implementation:

- Add a bundled Warp skill, for example `resources/bundled/skills/swarm-coordinator/SKILL.md`, that describes coordinator behavior, conservative fan-out, status expectations, conflict handling, and synthesis requirements.
- Add a `/swarm` slash command in `app/src/ai/blocklist/controller/slash_command.rs` that invokes that bundled coordinator skill with the user's objective.
- Add a Command Palette action and Agent Mode UI affordance that produce the same request path as `/swarm`.

This keeps the hidden coordinator instructions out of the visible user prompt and avoids adding a new `AIAgentInput` variant or changing `warp_multi_agent_api` for v1.

Avoid:

- Adding a new tool type for "StartSwarm" in the first pass.
- Adding a second orchestration service parallel to `StartAgentExecutor`, `SendMessageToAgentExecutor`, `OrchestrationEventService`, or `OrchestrationEventStreamer`.
- Letting `/swarm` work when `AISettings::is_orchestration_enabled` would prevent the actual tools from being exposed.

### 2. Add a lightweight swarm marker and launch metadata

Add a minimal per-conversation marker for command center conversations that started through the Swarm entry point. The marker should be persisted with conversation state only if the current persistence model can absorb it without a broad migration. If persistence is expensive, derive the first iteration from visible root-task input and child conversations, but keep the marker interface isolated so persistence can be added later.

Suggested shape:

```rust
pub enum OrchestrationMode {
    AdHoc,
    Swarm {
        objective: String,
        created_from: SwarmEntryPoint,
        max_workers: u8,
    },
}
```

The marker belongs close to `AIConversation`, because `AIConversation` already owns parent-child metadata, agent names, remote-child state, and event cursor data (`app/src/ai/agent/conversation.rs:213`). Do not store pane IDs or UI expansion state in the conversation model.

### 3. Render a Swarm status board by reusing child-conversation state

Introduce an expanded `SwarmStatusBoard` under `app/src/ai/blocklist/agent_view/`, or evolve `ChildAgentStatusCard` into a shared child-agent status renderer with two presentations:

- Compact child-agent cards for existing ad hoc child agents.
- Swarm board rows for conversations marked as Swarm command centers.

Data should come from:

- `AgentViewController` active conversation ID.
- `BlocklistAIHistoryModel::child_conversations_of(parent_id)` (`app/src/ai/blocklist/history_model.rs:385`).
- `AIConversation::agent_name`, `AIConversation::status`, title, run ID, remote-child marker, and last exchange.
- Existing `TerminalAction::RevealChildAgent` and pane-group reveal flow.

Board actions:

- Reveal/focus worker: reuse `TerminalAction::RevealChildAgent`.
- Dismiss row: keep local UI state, as `ChildAgentStatusCard` already does.
- Stop/retry/message: wire in follow-up slices after the board can accurately render running/completed/failed rows. Do not fake stop/retry affordances before the runtime path exists.

### 4. Keep child panes hidden-first

The pane system already supports the product requirement:

- `NewPaneVisibility::HiddenForChildAgent` (`app/src/pane_group/mod.rs:771`) prevents launch-time layout disruption.
- `insert_terminal_pane_hidden_for_child_agent` (`app/src/pane_group/mod.rs:3928`) creates hidden local child panes.
- `insert_ambient_agent_pane_hidden_for_child_agent` (`app/src/pane_group/mod.rs:3960`) creates hidden remote child panes.
- reveal is routed from terminal action to terminal event to pane-group show/focus (`app/src/terminal/view.rs:25512`, `app/src/pane_group/pane/terminal_pane.rs:1109`).

Do not create a new pane-management path for Swarm. The main needed work is improving the status board so users can understand and reveal workers intentionally.

### 5. Preserve orchestration event delivery

For OrchestrationV2, continue using:

- `StartAgentExecutor` to register watched child run IDs after startup (`app/src/ai/blocklist/action_model/execute/start_agent.rs:112`).
- `OrchestrationEventStreamer` to reconnect SSE streams when watched run IDs change (`app/src/ai/blocklist/orchestration_event_streamer.rs:153`).
- `SendMessageToAgentExecutor` to use `send_agent_message` with the sender run ID (`app/src/ai/blocklist/action_model/execute/send_message.rs:59`).

The Swarm UI should subscribe to existing history and controller events rather than introducing its own network poller.

### 6. Rollout sequence

1. Swarm coordinator skill and `/swarm` slash command.
2. Command Palette and Agent Mode entry point that call the same flow.
3. Swarm marker plus compact board that renders child rows, statuses, reveal, and links.
4. Directed message UI from command center to workers.
5. Stop/retry/partial-synthesis controls once runtime paths are proven.
6. Persistence polish for restored Swarm command centers and restored board state.

This order gives a usable proof of concept quickly while keeping risky runtime controls behind concrete implementation proof.

## End-to-End Flow

```mermaid
sequenceDiagram
    participant User
    participant CommandCenter as Command Center Conversation
    participant Coordinator as Coordinator Agent
    participant Runtime as Existing StartAgent/Message Runtime
    participant Workers as Worker Conversations
    participant Board as Swarm Status Board

    User->>CommandCenter: Start /swarm with objective
    CommandCenter->>Coordinator: Invoke swarm coordinator instructions
    Coordinator->>CommandCenter: Proposed roster and plan
    User->>CommandCenter: Start
    Coordinator->>Runtime: StartAgent for each worker
    Runtime->>Workers: Create hidden child conversations/panes
    Runtime->>Board: History events update child rows
    Workers->>Runtime: Status, messages, lifecycle events
    Runtime->>Coordinator: SendMessage/EventsReceived inputs
    Coordinator->>CommandCenter: Final synthesis
    User->>Board: Reveal worker when needed
    Board->>Workers: Focus existing hidden/revealed pane
```

## Testing and Validation

Map product behavior to these checks:

- PRODUCT 1-5: unit tests for `/swarm` parsing, orchestration-disabled fallback, default roster prompt construction, and max-worker guard.
- PRODUCT 6-10: pane-group tests around hidden child panes, reveal, focus existing pane, close-as-hide behavior, and no duplicate reveal. Existing coverage in `app/src/pane_group/mod_tests.rs` and `app/src/pane_group/tree_tests.rs` should be extended rather than duplicated.
- PRODUCT 7, 18, 23, 30: view/model tests for `SwarmStatusBoard` or evolved `ChildAgentStatusCard` using `BlocklistAIHistoryModel::start_new_child_conversation` and status updates.
- PRODUCT 11-15: tests for directed message action rendering and delivery results using `SendMessageToAgentExecutor` mock paths. Include OrchestrationV2 enabled and disabled cases if v1 remains supported.
- PRODUCT 16-19: tests for stop/retry/partial synthesis should land only with the runtime controls. Until then, assert those buttons are absent when unsupported.
- PRODUCT 24: restore tests for parent-child indexes and hidden child pane reconstruction, extending the code paths at `app/src/pane_group/mod.rs:3010` and `app/src/ai/blocklist/history_model/conversation_loader.rs`.
- PRODUCT 25-26: tests that Swarm entry points are disabled or explain fallback when `AISettings::is_orchestration_enabled` is false, AI is disabled, or the session type is not local.
- PRODUCT 28-29: interaction tests for keyboard focus order and accessible row labels once the board UI lands.

Suggested targeted commands after implementation slices:

```text
cargo test -p warp --lib slash_command
cargo test -p warp --lib child_agent_status_card
cargo test -p warp --lib orchestration_events
cargo test -p warp --lib orchestration_event_streamer
cargo test -p warp --lib start_agent
cargo test -p warp --lib pane_group
```

Manual proof for the first usable slice:

1. Start Warp with orchestration enabled.
2. Run `/swarm <objective>` in a local Agent Mode session.
3. Confirm the coordinator proposes a roster before launching workers.
4. Start the swarm.
5. Confirm child workers appear in the status board without changing the visible pane layout.
6. Reveal one worker and confirm the existing command center remains accessible.
7. Send a directed message from the coordinator path and confirm it appears in the recipient worker.
8. Restart Warp and confirm the command center can still show known workers and reveal restored child conversations.

## Risks and Mitigations

- Risk: The first implementation depends too much on prompt behavior and produces inconsistent worker plans.
  Mitigation: put coordinator instructions in a bundled skill, keep defaults conservative, and write golden conversion/rendering tests around the launch input.

- Risk: Swarm becomes a separate orchestration stack.
  Mitigation: route through existing `StartAgent`, `SendMessageToAgent`, child-pane, and history models.

- Risk: multiple workers make conflicting edits.
  Mitigation: product requires conflict disclosure; first technical slice should not auto-merge or auto-accept competing diffs.

- Risk: StartAgent is serial today, so a large swarm does not actually launch all workers at the same instant.
  Mitigation: cap default worker count and treat parallelism as "concurrent after startup"; optimize executor parallelism only after correctness is proven.

- Risk: restored local child agents cannot resume like remote workers.
  Mitigation: render stale/restored state honestly and keep completed transcripts inspectable.

- Risk: approval requests become ambiguous when several workers ask at once.
  Mitigation: every approval row and telemetry event must carry the worker conversation ID and display name.

## Follow-ups

- Add richer role templates for common workflows such as "research plus implementation plus review" and "design plus frontend plus accessibility".
- Consider a dedicated Swarm tab in the details panel if the board grows beyond what fits above the message bar.
- Consider branch/worktree isolation per worker for code-modifying swarms after the core UX and status model are stable.
- Consider swarm-specific telemetry once the launch path, worker count, reveal, stop, retry, and synthesis behaviors are finalized.
