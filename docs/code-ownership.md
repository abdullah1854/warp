# Code Ownership Map

This page helps contributors find the right area of the repository and ask focused questions. It is not an assignment map and does not grant review ownership; maintainers still route reviews through the normal GitHub/Oz flow.

## How to use this map

- Use it to decide which files and tests to read before making a change.
- Mention the relevant area in issues and PR descriptions.
- Ask **@oss-maintainers** for routing help when an issue crosses multiple areas.
- Prefer existing patterns in the area you are changing before introducing new abstractions.

## Product and code areas

| Area | Common paths | Typical validation |
| --- | --- | --- |
| Terminal behavior | `app/src/terminal/`, `crates/warp_terminal/` | Unit tests, focused nextest, integration tests for shell/UI flows |
| Workspace and app shell | `app/src/workspace/`, top-level app UI modules | Focused app tests, integration tests for visible flows |
| WarpUI framework | `crates/warpui/`, `crates/warpui_core/`, `crates/ui_components/` | Unit tests, visual/manual validation, integration tests for interactions |
| Editor behavior | `crates/editor/`, editor-related app UI | Unit tests for editing primitives and focused UI validation |
| AI and agents | `app/src/ai/`, agent-related crates and resources | Unit tests, integration tests, server/API dependency checks |
| Settings and preferences | `app/src/settings/`, `crates/settings*` | Unit tests, persistence tests, UI validation |
| Persistence | `crates/persistence/`, migrations, schema files | Migration tests, schema checks, focused persistence tests |
| GraphQL and server-backed data | `crates/graphql/`, `crates/warp_graphql_schema/`, feature call sites | Generated-code checks, mocked client tests, server API checklist |
| Completions and command intelligence | `crates/warp_completer/`, command-signature crates | Focused nextest, v2 feature tests where relevant |
| Integration tests | `crates/integration/` | Targeted integration test runs and CI |
| Build, CI, and release automation | `script/`, `.github/workflows/`, `.github/actions/` | Local script checks, workflow review, maintainer coordination |
| Docs and contributor experience | `README.md`, `CONTRIBUTING.md`, `FAQ.md`, `docs/` | Link checks, readability review |

## Cross-cutting changes

Some changes need extra coordination because they affect multiple areas:

- Feature flags and rollout behavior.
- Authentication, teams, billing, Drive, hosted agents, or other cloud-backed behavior.
- Release workflows, signing, storage, or private credentials.
- Public API, GraphQL schema, or generated-code changes.
- Large UI redesigns or changes that require mocks.

For these, start from an issue, confirm readiness, and document the plan before implementation.

## Asking for routing help

When asking for help, include:

- The issue or behavior you are trying to change.
- The files you think are relevant.
- The validation you plan to run.
- Any server/API, design, release, or feature-flag dependency.

This makes it easier for maintainers and Oz to route the work to the right reviewer.
