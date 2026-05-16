# First Contribution Guide

This guide helps new contributors find a useful, reviewable first change in the Warp client repository.

## Find a good issue

Start from an existing issue whenever possible. Issues are where maintainers, contributors, and Oz agree on scope before a PR is opened.

Good searches:

- [`ready-to-implement`](https://github.com/warpdotdev/warp/issues?q=is%3Aissue+is%3Aopen+label%3Aready-to-implement) — code changes are welcome.
- [`ready-to-spec`](https://github.com/warpdotdev/warp/issues?q=is%3Aissue+is%3Aopen+label%3Aready-to-spec) — start with a product and tech spec.
- [`good first issue`](https://github.com/warpdotdev/warp/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) — smaller issues intended for new contributors when available.
- [`help wanted`](https://github.com/warpdotdev/warp/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) — issues where maintainers would especially welcome community help when available.

If an issue looks actionable but has no readiness label, comment with a short note about what you want to work on and mention **@oss-maintainers** to request triage.

## Pick the right contribution path

- **Triaged bug**: open a code PR. Bug reports are implicitly `ready-to-implement` once accepted.
- **Feature with `ready-to-spec`**: open a spec PR first under `specs/GH<issue-number>/`.
- **Feature with `ready-to-implement`**: open a code PR using the approved design.
- **Issue with `needs-mocks`**: wait for design mocks before implementing UI.
- **Security issue**: do not open a public issue or PR with exploit details; follow `SECURITY.md`.

## Recommended first changes

Good first changes usually have a small blast radius and clear validation path:

- Docs fixes or public contributor-doc improvements.
- Regression tests for confirmed bugs.
- Small terminal behavior fixes with a focused reproduction.
- Isolated parser, formatter, editor, completion, or settings fixes with unit tests.
- UI polish that is already scoped in an issue and does not require new design decisions.

Avoid starting with broad refactors, new cloud-backed features, authentication flows, large UI redesigns, or changes that require private server coordination unless a maintainer has confirmed the plan.

## Before opening a PR

1. Read `CONTRIBUTING.md` for the full process.
2. Read `docs/architecture.md` for the area you are changing.
3. Add tests following `docs/testing.md`.
4. Run the fastest relevant validation locally, then `./script/presubmit` before final review.
5. Keep the PR focused on one logical change.
6. Add a changelog entry when the PR changes user-visible behavior.

## If you get stuck

- Search similar code and tests before inventing a new pattern.
- Ask on the issue with what you tried, what failed, and which files you think are relevant.
- Mention **@oss-maintainers** if the issue needs readiness clarification, design input, or escalation.
