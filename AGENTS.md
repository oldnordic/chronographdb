# Repository Guidelines

## Project Structure & Module Organization
Core Rust code lives in `src/`, organized by domain modules such as `storage/`, `spatial/`, `mvcc/`, `acceleration/`, `engine/`, `auth/`, and `tls/`. CLI binaries are in `src/bin/` (for example `geographdb.rs` and `geographdb_optimized.rs`).  
Integration and property tests live in `tests/` (`*_integration_test.rs`, `*_properties.rs`, recovery suites). Benchmarks are in `benches/`. Runnable demos and experiments are in `examples/`. Formal verification artifacts are in `verification/` (Lean, Dafny, LSTS). Research notes and implementation docs are in `docs/` and `research/`.

## Build, Test, and Development Commands
- `cargo check` - fast compile/type check before commits.
- `cargo build --release` - optimized build.
- `cargo test` - run full test suite.
- `cargo test --test scrdt_convergence_properties --features verification -- --nocapture` - run core verification property tests (mirrors CI).
- `cargo clippy -- -D warnings` - lint; warnings are treated as errors.
- `cargo bench --bench temporal_query_scaling -- 100_versions` - benchmark sanity path used in workflow.
- `cargo build --release --features rocm-acceleration` - ROCm-enabled build when HIP/ROCm is installed.

## Coding Style & Naming Conventions
Use Rust 2021 idioms, 4-space indentation, and keep modules focused by subsystem. File and module names use `snake_case`; types use `CamelCase`; constants use `SCREAMING_SNAKE_CASE`. Prefer explicit error propagation (`anyhow`/`thiserror`) over `unwrap()` in production paths. Run `cargo fmt` and `cargo clippy -- -D warnings` before opening a PR.

## Testing Guidelines
Place integration tests in `tests/` and keep names behavior-focused (for example `recovery_integrity_redo_undo_checkpoint.rs`). Use property tests (`proptest`) for invariants and concurrency/recovery edge cases. For feature-specific code, run tests with the matching feature flag (`verification`, `queries-temporal`, `spatial-joins`, `rocm-acceleration`) in addition to default `cargo test`.

## Commit & Pull Request Guidelines
Recent history follows Conventional Commit style: `feat:`, `fix:`, `refactor:`, `fix(test):`. Keep subjects imperative and scoped when useful (example: `fix(storage): prevent WAL replay deadlock`).  
PRs should include:
- clear problem statement and approach,
- linked issue/task when applicable,
- test evidence (exact commands run),
- benchmark deltas for performance-sensitive changes,
- screenshots/log snippets only when they clarify behavior.

## Security & Configuration Notes
Never commit secrets from `.env` or generated datasets/logs. GPU paths depend on system ROCm/HIP libraries; keep CPU fallback behavior intact when adding acceleration code.
