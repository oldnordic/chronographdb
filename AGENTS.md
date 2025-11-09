# Repository Guidelines

## Project Structure & Module Organization
Source code for the GeoGraphDB engine lives in `src/`, organized by subsystems such as `mvcc/`, `spatial/`, `storage/`, and `engine/`. GPU kernels and shaders reside in `kernels/` and `shaders/`; reusable benchmarks and demos live under `examples/` and `benches/`. Integration and regression suites sit in `tests/`, while `data/` holds reference node/edge snapshots used by crash and recovery scenarios. Documentation, research notes, and quality audits are in `docs/`, `research/`, and the top-level `QUALITY*` reports.

## Build, Test, and Development Commands
- `cargo fmt && cargo clippy --all-targets --all-features`: format and lint every crate before committing.
- `cargo test --all-features`: full CPU test pass (covers integration cases in `tests/`).
- `cargo test --test full_stack_integration_test`: focused scenario for DB bring-up.
- `cargo run -- benchmark` / `cargo run -- demo`: exercise benchmarks or the interactive explorer with the default dataset.
- `cargo bench --package geographdb_prototype`: compare changes against recorded logs in `benchmark_*.log`.

## Coding Style & Naming Conventions
Follow standard Rust style (4-space indentation, trailing commas, `snake_case` for functions/modules, `PascalCase` for types, `SCREAMING_SNAKE_CASE` for constants). Prefer explicit lifetimes and `Arc`-aware cloning in concurrency modules. Keep modules focused; if a file exceeds ~400 lines split it (e.g., `mvcc/epoch_manager.rs`). Document safety invariants with `/// # Safety` or inline comments when touching `unsafe` blocks. Run `cargo fmt` before pushing; CI enforces it.

## Testing Guidelines
Write deterministic unit tests in-module and place cross-cutting or property tests inside `tests/`. Use `proptest` regressions under `tests/scrdt_convergence_properties.rs` to extend the provided corpus; commit new seeds to the adjacent `.proptest-regressions` file. Prefer naming tests after the behavior under scrutiny (e.g., `mvcc_prevents_phantoms`). When touching WAL or recovery logic, re-run `cargo test --test recovery_integrity_redo_undo_checkpoint -- --ignored` to cover the slower paths. Upload new benchmark numbers if performance-sensitive code changes.

## Commit & Pull Request Guidelines
Commits follow Conventional Commits (`feat(storage): add columnar WAL compaction`). Keep messages action-oriented and describe why the change is needed. Each PR should include: short summary, reproduction or validation steps (`cargo test --all-features`, benchmark deltas), linked issues or tasks from `TASK_TRACKER.md`, and screenshots/log excerpts when touching CLI diagnostics. Ensure `cargo fmt`, `cargo clippy`, and the relevant targeted tests pass locally before requesting review.
