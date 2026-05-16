## Summary

Warp already supports spawning individual agents via `StartAgent` and `SendMessageToAgent`. This feature introduces **Agent Swarm Mode**: a user-facing workflow to spawn, observe, and coordinate multiple AI agents working in parallel on a shared task. Agents run in dedicated terminal panes, broadcast updates to a central conductor, and can be paused, redirected, or merged by the user at any time.

## Behavior

### 1. Swarm Creation

1. When the user opens the Command Palette (or types a slash-command) and selects **"Start Agent Swarm"**, Warp prompts for:
   - A **task description** (e.g., "Refactor the auth module to use async traits").
   - A **swarm preset** or custom agent roster. Presets include:
     - `writer-reviewer` (2 agents)
     - `test-triage-fix` (3 agents)
     - `custom` (user-defined count and roles)

2. For custom swarms, the user can define up to 4 agents, each with:
   - A **name** (display label in the pane header)
   - A **role prompt** (system-level instructions, e.g., "You are a security reviewer. Audit every diff for SQL injection risks.")
   - An **execution mode**: `Local` (embedded) or `Remote` (via `StartAgentExecutionMode::Remote`)

3. Upon confirmation, Warp:
   - Splits the current tab into a grid of terminal panes, one per agent.
   - Each pane is seeded with a distinct `BlockId` stream and agent identity.
   - A **Conductor Bar** appears at the top of the tab: a sticky header showing swarm status, agent health icons, and global controls (Pause All, Merge Outputs, Cancel Swarm).

### 2. Agent Lifecycle in Panes

4. Each agent pane behaves like a normal Warp agent session with these additions:
   - The pane header shows the agent **name**, **status icon** (idle, thinking, blocked-on-user, error), and a **message count** badge.
   - Agent output streams into the pane as standard blocks (command output, diffs, text).
   - Agents can invoke the same actions as a solo agent (`ReadFiles`, `RequestFileEdits`, `RequestCommandOutput`, etc.).
   - When an agent requests a **risky action** (e.g., file edits, shell commands with side effects), the pane enters a **blocked-on-user** state. The user must approve or deny the action in that specific pane; other agents continue uninterrupted.

5. Agents communicate with each other via the **Swarm Bus** (backed by `SendMessageToAgent` and `warp_multi_agent_api`):
   - By default, all agents are subscribed to a broadcast topic for the swarm.
   - Agents can send structured messages: `progress_update`, `findings`, `request_handoff`, `needs_help`.
   - Messages appear as compact notification blocks in the recipient agent's pane, optionally expanding to show full content.

### 3. Conductor Orchestration

6. The Conductor Bar provides global controls:
   - **Pause All**: Halts all agent LLM inference and action execution. Agents finish their current atomic operation, then enter a paused state. Each pane shows a "Paused" overlay.
   - **Resume All**: Restarts all agents from where they left off.
   - **Merge Outputs**: Collapses all agent panes into a single summary pane, interleaving outputs chronologically. A toggle switches between "Grid View" and "Merged View".
   - **Cancel Swarm**: Gracefully terminates all agents. Each agent is given a 5-second window to finish its current action before forced cancellation. A confirmation modal appears if any agent has unapproved risky actions pending.

7. The Conductor also enforces **swarm-wide invariants**:
   - If two agents attempt to edit the same file concurrently, the second agent is blocked until the first completes its edit and publishes a `file_unlocked` message.
   - If an agent enters an error loop (3 consecutive action failures), the Conductor automatically pauses that agent and surfaces a toast: `"Agent <name> has hit an error loop. Review or restart?"`

### 4. User Intervention

8. The user can interact with any agent pane individually:
   - **Focus a pane**: Clicking a pane makes it the active agent. The user can type a message directly into that agent's input stream (e.g., "Ignore the CSS files, focus on the Rust backend").
   - **Re-prompt an agent**: Right-click a pane → "Re-prompt with new instructions." This sends a new system prompt without restarting the agent session.
   - **Kill an agent**: Right-click a pane → "Kill Agent." The pane closes, and remaining agents are notified via the Swarm Bus.
   - **Add an agent mid-swarm**: The Conductor Bar has a "+" button to spawn an additional agent with a new role. Warp splits the grid dynamically to accommodate the new pane.

9. Keyboard shortcuts:
   - `Ctrl+Shift+S` opens the Swarm command palette.
   - `Cmd/Ctrl+1..4` jumps focus to agent panes 1 through 4.
   - `Cmd/Ctrl+Shift+P` toggles Pause All / Resume All when a swarm is active.

### 5. Completion and Artifacts

10. When an agent completes its task (or the user clicks **"Finish Swarm"**), Warp:
    - Collects all file edits from all agents and presents a **unified diff review** panel.
    - Shows a summary of what each agent accomplished (generated by a lightweight summarization pass or explicitly provided by each agent via a `completion_report` message).
    - Offers to apply all safe changes (read-only edits, new files) automatically, while queuing risky changes for individual approval.

11. Swarm sessions are persisted to the SQLite workspace database (`persistence` crate) with:
    - The original task description, agent roster, and role prompts.
    - A serialized log of all inter-agent messages and user interventions.
    - This allows the user to resume a swarm after restarting Warp.

### 6. Edge Cases and Error States

12. **Agent crash or disconnect**: If a remote agent loses connection, its pane shows a red "Disconnected" state. The user can retry the connection or kill the pane. Other agents continue. The Conductor bar updates the health icon.

13. **Empty swarm**: If the user cancels during swarm creation before any agents spawn, no panes are created and no state is persisted.

14. **Single agent swarm**: Creating a swarm with 1 agent is allowed but behaves identically to a normal solo agent session, with the Conductor Bar hidden to reduce UI noise.

15. **Tab closure**: If the user closes the tab containing the swarm, Warp prompts: `"Closing this tab will cancel the active swarm. Proceed?"` with options: Cancel Swarm, Background Swarm (agents continue invisibly, accessible via a swarm status indicator in the title bar), or Keep Tab Open.

16. **Theme and accessibility**: The Conductor Bar and agent pane headers use the active Warp theme. Agent status icons include both color and shape cues for colorblind accessibility. Focus states are visible via high-contrast outlines.

17. **Performance guardrails**: If a swarm generates more than 100 blocks per agent within a 60-second window, the Conductor pauses that agent and warns the user about potential runaway output. The user can override and resume.

## Figma

Figma: none provided. The feature is primarily a terminal UX enhancement with pane management and a sticky header bar. Visual design should follow existing Warp pane splitting and agent session UI conventions.
