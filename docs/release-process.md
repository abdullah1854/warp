# Release Process

This page gives contributors a public overview of how local changes become user-visible releases. Maintainers own the final release workflow, but contributors should understand channels, changelog entries, and cherry-pick expectations.

## Release channels

Warp uses multiple release channels so changes can be validated before reaching stable users. Channel-specific release automation lives under `.github/workflows/`, and release-channel metadata is described by `.github/workflows/release_configurations.json`.

In general:

- Development and preview channels receive changes earlier.
- Stable receives changes after additional validation.
- Server-backed features may need to wait until the required backend behavior is stable on the relevant production backend.

## Changelog entries

The default PR template includes changelog placeholders. Add a changelog entry when the PR changes user-visible behavior.

Common prefixes:

- `CHANGELOG-NEW-FEATURE:` for sizable new features.
- `CHANGELOG-IMPROVEMENT:` for improvements to existing behavior.
- `CHANGELOG-BUG-FIX:` for fixes to known bugs or regressions.
- `CHANGELOG-IMAGE:` for a release-note image URL.
- `CHANGELOG-OZ:` for Oz-related updates.

Docs-only, refactor-only, test-only, and internal-only changes usually do not need a changelog entry.

## Feature releases

Before broad release, feature work should have:

- An approved issue/spec path as described in `CONTRIBUTING.md`.
- Tests that cover the shipped behavior.
- Feature flag or channel gating where appropriate.
- Documentation or help-content updates when user-facing behavior changes.
- A rollback or disablement path for risky changes.

## Cherry-picks

Cherry-picks are maintainer-managed exceptions for moving a specific fix into a release branch. A cherry-pick should have:

- A clear justification.
- Focused testing notes.
- Validation on the relevant release channel when applicable.
- Extra caution later in the release week or when the change is broad.

Most contributors should not start with cherry-pick work unless a maintainer asks for it.

## Fork-friendly CI

Some CI jobs require trusted credentials or infrastructure and may be skipped or reduced for forked PRs. This is expected. Contributors should still provide the strongest local validation available and document any coverage that requires trusted CI.

## Maintainer-owned release automation

Release workflows under `.github/workflows/` are part of the release system and may depend on private credentials, signing, storage, Sentry, or internal coordination. Changes to release automation should be small, well-scoped, and coordinated with maintainers.
