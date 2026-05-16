# Server API Guide

The Warp client is open source, but several product surfaces depend on Warp backend services that are not part of this repository. This guide explains how contributors should handle client changes with server/API dependencies.

## When this applies

Use this checklist when a PR:

- Adds a new GraphQL query, mutation, subscription, field, or enum value.
- Starts using an existing server API in a new client channel or feature area.
- Changes client behavior to match a server API breaking change.
- Requires authentication, Drive sync, hosted agent behavior, team data, or other cloud-backed state.
- Changes generated GraphQL schema or client code.

## Contributor principles

- Keep client behavior safe against older or unavailable servers.
- Do not assume a private backend change is deployed everywhere.
- Gate risky or new backend-dependent paths by feature flag or channel when needed.
- Make loading, error, offline, permission-denied, and unsupported states user-visible where appropriate.
- Document the dependency clearly in the PR.

## PR checklist

For server-backed changes, answer these questions in the PR:

- Is this change required for compatibility with a server API breaking change?
- Does this change rely on a new server API?
- If it uses a new server API, is usage restricted to channels that point at staging or development backends until the API is stable?
- If it enables a server API on production-backed channels, has the API been stable for at least one server release cycle?
- What happens when the server omits the field, returns an error, times out, or denies permission?
- What local tests cover the client behavior without requiring private backend access?

## Compatibility guidance

Prefer additive client handling:

- Treat unknown enum values conservatively.
- Handle nullable and missing fields explicitly.
- Keep fallback UI for unavailable server capabilities.
- Avoid client crashes when backend data is malformed or stale.
- Preserve old behavior until the new API is available on the target channel.

## Generated GraphQL code

GraphQL schema and generated code live under `crates/graphql/` and `crates/warp_graphql_schema/`. When generated files change, include the source schema or generator input that produced them. Do not hand-edit generated output as the only change.

## Testing server-backed client behavior

Where possible, test client logic without private backend access:

- Unit-test response parsing and state transitions.
- Use fixtures or mocks for success and failure responses.
- Cover missing-field, permission, offline, and timeout behavior.
- Add integration coverage when the behavior can be exercised locally.

If trusted infrastructure is required for final validation, document that in the PR testing section.

## When to ask maintainers

Mention **@oss-maintainers** on the issue or PR before implementation if:

- You need a new backend endpoint or schema field.
- You need confirmation that a server API is stable on production.
- You are unsure which release channel can safely enable the behavior.
- The change affects authentication, billing, team, Drive, hosted agent, or security-sensitive data.
