# Testing Guide

Tests are expected for most code changes. The goal is not raw coverage; it is confidence that the behavior being shipped will keep working.

## What to test

- **Bug fixes**: add a regression test that would have failed before the fix.
- **Non-trivial logic**: add unit tests around the smallest stable API that captures the behavior.
- **User-facing flows**: add integration coverage under `crates/integration/` when the behavior can be exercised end to end.
- **Feature flags**: test enabled and disabled behavior when practical.
- **Persistence changes**: test migrations and schema-dependent behavior.
- **Server-backed behavior**: test local client handling of loading, success, error, permission, and unavailable states.

If a PR does not add tests, explain why in the PR. Good reasons include docs-only changes, mechanical refactors with no behavior change, or code that cannot be exercised locally and is covered by a linked follow-up.

## Local validation tiers

Use focused checks while iterating, then run broader validation before review.

### Fast checks

```bash
./script/check-fast
```

This checks formatting and runs clippy for default workspace members. It is intended for quick local feedback, not full CI parity.

### Focused tests

```bash
cargo nextest run -p <crate-name>
cargo nextest run -p <crate-name> <test-name-substring>
cargo test -p <crate-name> <test-name-substring>
```

Use focused tests for the crate or feature area you touched.

### Full presubmit

```bash
./script/presubmit
```

Run this before final review. It checks Rust formatting, clippy, native formatting, shader formatting, PowerShell linting when available, nextest, and doctests.

## Unit test placement

Prefer test files next to the module being tested using the existing convention:

```rust
#[cfg(test)]
#[path = "filename_tests.rs"]
mod tests;
```

or:

```rust
#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
```

Keep tests focused on behavior rather than implementation details that are likely to churn.

## Integration tests

Integration tests live under `crates/integration/` and exercise end-to-end UI and terminal behavior through the custom integration framework.

Add integration tests when:

- A user-visible workflow changes.
- Terminal behavior depends on shell interaction, UI state, or asynchronous events.
- A regression requires multiple app layers to reproduce.
- Unit tests would only validate a helper but not the shipped behavior.

When an integration test is impractical, document the reason in the PR and add the best lower-level test available.

## Fork-friendly CI expectations

Some checks require infrastructure or credentials that are not available to forked PRs. For example, SSH integration tests that rely on GCP-backed test VMs may be skipped for forks and still run in trusted CI after merge or in maintainer-triggered workflows.

If your change depends on coverage that cannot run from a fork:

- Add local/unit coverage for the client-side logic.
- Note the unavailable coverage in the PR testing section.
- Make the expected trusted-CI coverage explicit.

## Testing UI changes

For visible UI changes, validate:

- Light and dark themes.
- Keyboard navigation where relevant.
- Empty, loading, error, and permission-denied states.
- Long text, narrow layouts, and high-DPI rendering when relevant.
- Behavior over SSH when the feature affects terminal sessions or remote workflows.

## Testing server-backed changes

For client changes that depend on backend behavior, test the client independently where possible:

- Mocked success and error responses.
- Old-server or missing-field behavior.
- Offline and timeout handling.
- Feature-flag or channel gating.

See `docs/server-api.md` for the server/API dependency checklist used in PRs.
