# Architecture Guide

Warp is a Rust-based terminal and agentic development environment with a custom UI framework, cross-platform native integrations, cloud-backed product surfaces, and a large Cargo workspace.

This guide is a contributor map: it helps you decide where to start reading and which invariants to preserve.

## Repository layout

- `app/` — main Warp client application.
- `crates/` — shared workspace crates and platform abstractions.
- `crates/warpui/` and `crates/warpui_core/` — custom UI framework.
- `crates/integration/` — end-to-end integration-test framework.
- `crates/persistence/` — SQLite persistence and Diesel migrations.
- `crates/graphql/` and `crates/warp_graphql_schema/` — GraphQL client/schema code.
- `resources/` — bundled assets and runtime resources.
- `script/` — local setup, build, lint, test, and release helpers.
- `specs/` — product and technical specs for larger feature work.

## Main application areas

Most product-facing behavior starts in `app/`:

- `app/src/terminal/` — terminal emulation, shell integration, blocks, command execution, and terminal model state.
- `app/src/workspace/` — workspace/session surfaces and top-level UI composition.
- `app/src/ai/` — AI and agent-mode product surfaces.
- `app/src/drive/` — Warp Drive and cloud-synchronized objects.
- `app/src/auth/` — authentication and user/session state.
- `app/src/settings/` — settings UI and preference handling.

Shared logic often lives in crates rather than `app/`. Before adding new app-local code, check whether there is already a crate for the concept.

## WarpUI mental model

WarpUI uses an entity/handle pattern:

- A global app context owns models and views.
- Views and models are referenced with handles rather than direct ownership.
- Rendering is expressed through elements.
- Input and commands flow through actions and context objects.

When writing UI code:

- Keep state ownership explicit.
- Prefer existing components and layout patterns before adding new ones.
- Hide new UI behind the same feature flag that gates the behavior.
- Test both light and dark themes for visible UI changes.
- Consider keyboard navigation and accessibility for new interactive controls.

## Terminal model invariants

Be careful with terminal model locking. Holding multiple locks on the same terminal model from different call sites can deadlock and freeze the UI.

When touching terminal state:

- Check whether the current call stack already holds a terminal model lock.
- Prefer passing an already-locked reference down the call stack.
- Keep lock scopes as short as possible.
- Avoid calling functions that may reacquire the same lock while a lock is held.
- Add regression tests for shell/terminal behavior when feasible.

## Feature flags

Warp uses product-focused feature flags with runtime checks. Prefer `FeatureFlag::YourFlag.is_enabled()` over compile-time `cfg` guards unless the code cannot compile without conditional compilation.

A feature-flagged change should generally include:

- A high-level feature flag, not per-call-site flags.
- UI and behavior gated by the same flag.
- Tests for enabled and disabled behavior when practical.
- A cleanup plan once the feature reaches stable.

## Data and backend boundaries

The open-source repository contains the client. Some functionality depends on Warp backend services that are not part of this repository.

For backend-dependent work:

- Keep unsupported states explicit in the UI.
- Avoid enabling a new production server API path before it is stable.
- Gate client usage of new backend behavior by channel or feature flag when needed.
- Document server/API assumptions in the PR and tests.

See `docs/server-api.md` for the public contributor checklist.

## Where common changes usually live

- **Terminal behavior**: `app/src/terminal/`, `crates/warp_terminal/`, integration tests.
- **Text editing**: `crates/editor/`, editor-related app UI, unit tests.
- **Completions**: `crates/warp_completer/`, command-signature crates, focused nextest runs.
- **Settings**: `app/src/settings/`, settings value crates, persistence tests.
- **GraphQL/server-backed features**: `crates/graphql/`, `crates/warp_graphql_schema/`, relevant app feature area.
- **Persistence**: `crates/persistence/`, migrations, schema updates, migration tests.
- **UI components**: `crates/ui_components/`, `crates/warpui/`, app call sites.
- **Integration tests**: `crates/integration/`.
- **Agent-readable workflow docs**: `.agents/skills/`, `WARP.md`, and `specs/`.

## Specs for larger changes

Feature work that is not already `ready-to-implement` should start with a spec under `specs/GH<issue-number>/`:

- `PRODUCT.md` defines user-visible behavior and testable invariants.
- `TECH.md` explains current code context, proposed changes, data flow, risks, and validation.

Keep specs and implementation aligned as the design changes during review.
