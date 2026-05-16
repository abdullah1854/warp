# Developer Cheatsheet

This page collects common local-development commands. For repository-specific coding rules and deeper engineering notes, see `WARP.md`.

## Setup

```bash
./script/bootstrap
```

`./script/bootstrap` delegates to platform-specific setup for macOS, Linux, or Windows.

## Build and run

```bash
./script/run
```

Useful variants:

```bash
./script/run --release
./script/run --features with_local_server
SERVER_ROOT_URL=http://localhost:8082 WS_SERVER_URL=ws://localhost:8082/graphql/v2 ./script/run --features with_local_server
```

On macOS, `./script/run` builds and launches an app bundle. On Linux and Windows, it runs the appropriate Cargo binary directly.

## Validation tiers

Use the fastest command that gives confidence for the change you are making, then run the full presubmit before final review.

```bash
./script/check-fast
./script/presubmit
```

`./script/check-fast` runs formatting checks and clippy for the default workspace members. `./script/presubmit` runs the full repository presubmit suite.

## Formatting and linting

```bash
cargo fmt -- --check
cargo fmt
cargo clippy --workspace --exclude warp_completer --all-targets --tests -- -D warnings
cargo clippy -p warp_completer --all-targets --tests -- -D warnings
./script/run-clang-format.py -r --extensions 'c,h,cpp,m' ./crates/warpui/src/ ./app/src/
find . -name "*.wgsl" -exec wgslfmt --check {} +
```

## Tests

```bash
cargo nextest run
cargo nextest run --no-fail-fast --workspace --exclude command-signatures-v2
cargo nextest run -p warp_completer --features v2
cargo test --doc
cargo test -p <crate-name>
cargo nextest run -p <crate-name>
cargo nextest run <test-name-substring>
```

Integration tests live under `crates/integration/` and should be used for user-facing flows when the behavior can be exercised end to end.

## Common focused checks

```bash
cargo check -p <crate-name>
cargo clippy -p <crate-name> --all-targets --tests -- -D warnings
cargo nextest run -p <crate-name> <test-name-substring>
```

Focused checks are useful while iterating, but they are not a substitute for `./script/presubmit` before a PR is ready for review.

## Generated files and schemas

GraphQL schema and generated-code workflows are owned by the crates under `crates/graphql/` and `crates/warp_graphql_schema/`. When changing generated files, update the source schema or generator input rather than hand-editing generated output.

Database migrations live under `crates/persistence/migrations/`, and Diesel schema output is in `crates/persistence/src/schema.rs`.

## Troubleshooting local runs

- If build dependencies are missing, rerun `./script/bootstrap`.
- If a formatter command is missing, check the bootstrap output for platform-specific install steps.
- If an integration test needs cloud or SSH infrastructure that is unavailable from a fork, document the skipped coverage in the PR and rely on post-merge/internal CI for that portion.
