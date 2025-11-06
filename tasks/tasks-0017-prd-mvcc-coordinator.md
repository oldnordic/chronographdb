## Relevant Files

- `src/concurrency/coordinator.rs` - MVCC Coordinator with unified timestamp/epoch service
- `src/concurrency/timestamp.rs` - Unified timestamp service with atomic counters
- `src/concurrency/snapshot_composer.rs` - Cross-mode snapshot composition from individual mode views
- `src/concurrency/placement_policy.rs` - Placement policy with hot/cold classification
- `src/concurrency/migration.rs` - Migration between modes with automatic mode switching
- `src/concurrency/shared_apis.rs` - Shared APIs with minimal interface surface
- `src/concurrency/invariants.rs` - Global invariants enforcement across all modes
- `src/concurrency/visibility.rs` - Visibility control with global invariants
- `src/concurrency/publish.rs` - Monotonic publish with atomic and ordered publication
- `src/concurrency/reconstruction.rs` - Bounded reconstruction with upper bounds guarantee
- `src/concurrency/convergence.rs` - Convergence at fences with idempotent & deterministic merges
- `Cargo.toml` - Add verification dependencies (kani, loom, shuttle, dafny, lean)
- `.github/workflows/mvcc-coordinator.yml` - CI pipeline for MVCC Coordinator testing

### Notes

- What it is: One timestamp/epoch service: All modes consume begin_ts/end_ts (or gen_id) from the same coordinator.
- Where to use it: Cross-mode coordination, unified snapshot management, placement policy enforcement.
- Core idea: A single coordinator that manages all five MVCC modes with shared invariants.
- Cross-mode snapshot: A transaction @ snap_ts reads: tuples via Tuple-MVCC, hot spatial via A+D or RCU-SI (region-dependent), global "time" via LSTS (nearest slice + roll-forward), federated inputs via sCRDT fenced merge already consolidated ≤ snap_ts.
- Placement policy: Hot, churning voxels → A+D-MVCC. Mostly static tiles → RCU-SI. Historical/time-travel → LSTS-MVCC. Attributes/metadata → Tuple-MVCC. Edge/federated edits → sCRDT-MVCC → fenced merges.
- Migration between modes: A+D subtree that cools → compact into LSTS slice. RCU-SI subtree that heats up → switch to A+D on next publish. Edge CRDT merges materialize as Tuple-MVCC + A+D commits.
- Minimal APIs & invariants (shared across modes): begin_tx() → tx_id, begin_ts; read_snapshot(snap_ts) → view (mode-composed); write(delta) → staged; commit(tx_id) → end_ts (enforces happens-before across modes).
- Global invariants: Visibility: begin_ts ≤ snap_ts < end_ts across all records/nodes/slices. Monotonic publish: gen/anchor publication is atomic and ordered. Bounded reconstruction: A+D and LSTS guarantee upper bounds (delta chain length / log window). Convergence at fences: sCRDT merges are idempotent & deterministic.
- Verification plan (who proves what): Kani (arithmetic, bounds, ID generation, log indices, epoch math). Loom/Shuttle (interleavings—delta publish vs readers (A+D), RCU swaps, GC migration). Dafny (specs for visibility, split/merge legality, slice+log totality). Lean (equivalence theorems (anchor⊕delta == intended state; slice⊕replay == intended state; CRDT convergence; snapshot semantics)).

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design MVCC Coordinator with unified timestamp/epoch service
  - [ ] 1.2 Design single timestamp/epoch service: All modes consume begin_ts/end_ts (or gen_id) from the same coordinator
  - [ ] 1.3 Design cross-mode snapshot: A transaction @ snap_ts reads across all MVCC modes
  - [ ] 1.4 Design placement policy: Hot → A+D, Cold → RCU-SI, Historical → LSTS, Edge → sCRDT
  - [ ] 1.5 Design migration between modes: A+D → LSTS, RCU-SI → A+D, sCRDT → Tuple-MVCC+A+D
  - [ ] 1.6 Design minimal APIs & invariants shared across all modes
  - [ ] 1.7 Design global invariants: Visibility, Monotonic publish, Bounded reconstruction, Convergence at fences
  - [ ] 1.8 Design verification plan with Kani, Loom/Shuttle, Dafny, Lean across all modes

- [ ] 2.0 Implement MVCC Coordinator core
  - [ ] 2.1 Implement unified timestamp service with atomic counters
  - [ ] 2.2 Implement single timestamp/epoch service: All modes consume begin_ts/end_ts (or gen_id) from the same coordinator
  - [ ] 2.3 Implement atomic timestamp generation with global ordering
  - [ ] 2.4 Implement transaction ID assignment with epoch-based sequencing
  - [ ] 2.5 Implement reader registration for safe garbage collection
  - [ ] 2.6 Implement thread safety for concurrent timestamp access

- [ ] 3.0 Implement Cross-Mode Snapshot
  - [ ] 3.1 Implement transaction @ snap_ts reads: tuples via Tuple-MVCC
  - [ ] 3.2 Implement transaction @ snap_ts reads: hot spatial via A+D or RCU-SI (region-dependent)
  - [ ] 3.3 Implement transaction @ snap_ts reads: global "time" via LSTS (nearest slice + roll-forward)
  - [ ] 3.4 Implement transaction @ snap_ts reads: federated inputs via sCRDT fenced merge already consolidated ≤ snap_ts
  - [ ] 3.5 Implement consistent view across all MVCC modes
  - [ ] 3.6 Implement visibility control with global invariants
  - [ ] 3.7 Implement snapshot composition from multiple mode views

- [ ] 4.0 Implement Placement Policy
  - [ ] 4.1 Implement placement policy: Hot, churning voxels → A+D-MVCC
  - [ ] 4.2 Implement placement policy: Mostly static tiles → RCU-SI
  - [ ] 4.3 Implement placement policy: Historical/time-travel → LSTS-MVCC
  - [ ] 4.4 Implement placement policy: Attributes/metadata → Tuple-MVCC
  - [ ] 4.5 Implement placement policy: Edge/federated edits → sCRDT-MVCC → fenced merges
  - [ ] 4.6 Implement hot/cold classification for placement decisions
  - [ ] 4.7 Implement automatic mode selection based on workload patterns

- [ ] 5.0 Implement Migration Between Modes
  - [ ] 5.1 Implement migration: A+D subtree that cools → compact into LSTS slice
  - [ ] 5.2 Implement migration: RCU-SI subtree that heats up → switch to A+D on next publish
  - [ ] 5.3 Implement migration: Edge CRDT merges materialize as Tuple-MVCC + A+D commits
  - [ ] 5.4 Implement automatic trigger for mode migration based on usage patterns
  - [ ] 5.5 Implement seamless transition between MVCC modes without data loss
  - [ ] 5.6 Implement consistency preservation during mode migration

- [ ] 6.0 Implement Shared APIs & Invariants
  - [ ] 6.1 Implement minimal APIs: begin_tx() → tx_id, begin_ts
  - [ ] 6.2 Implement minimal APIs: read_snapshot(snap_ts) → view (mode-composed)
  - [ ] 6.3 Implement minimal APIs: write(delta) → staged
  - [ ] 6.4 Implement minimal APIs: commit(tx_id) → end_ts (enforces happens-before across modes)
  - [ ] 6.5 Implement global invariants: Visibility: begin_ts ≤ snap_ts < end_ts across all records/nodes/slices
  - [ ] 6.6 Implement global invariants: Monotonic publish: gen/anchor publication is atomic and ordered
  - [ ] 6.7 Implement global invariants: Bounded reconstruction: A+D and LSTS guarantee upper bounds
  - [ ] 6.8 Implement global invariants: Convergence at fences: sCRDT merges are idempotent & deterministic

- [ ] 7.0 Implement Storage Integration
  - [ ] 7.1 Implement integration with existing Tuple-MVCC implementation
  - [ ] 7.2 Implement integration with existing A+D-MVCC implementation
  - [ ] 7.3 Implement integration with existing RCU-SI implementation
  - [ ] 7.4 Implement integration with existing LSTS-MVCC implementation
  - [ ] 7.5 Implement integration with existing sCRDT-MVCC implementation
  - [ ] 7.6 Implement memory mapping compatibility with cross-mode snapshots
  - [ ] 7.7 Implement thread safety for concurrent cross-mode operations

- [ ] 8.0 Implement Verification Hooks
  - [ ] 8.1 Implement Kani proofs: arithmetic, bounds, ID generation, log indices, epoch math
  - [ ] 8.2 Implement Loom/Shuttle tests: interleavings—delta publish vs readers (A+D), RCU swaps, GC migration
  - [ ] 8.3 Implement Dafny specs: specs for visibility, split/merge legality, slice+log totality
  - [ ] 8.4 Implement Lean theorems: equivalence theorems (anchor⊕delta == intended state; slice⊕replay == intended state; CRDT convergence; snapshot semantics)
  - [ ] 8.5 Integrate verification with existing CI pipeline

- [ ] 9.0 Testing and validation
  - [ ] 9.1 Implement unit tests for unified timestamp service
  - [ ] 9.2 Implement unit tests for cross-mode snapshot composition
  - [ ] 9.3 Implement unit tests for placement policy enforcement
  - [ ] 9.4 Implement unit tests for mode migration
  - [ ] 9.5 Implement unit tests for shared APIs and global invariants
  - [ ] 9.6 Implement integration tests with all five MVCC modes
  - [ ] 9.7 Implement verification tests with Kani, Loom/Shuttle, Dafny, Lean
  - [ ] 9.8 Implement performance benchmarks for cross-mode operations
  - [ ] 9.9 Implement stress tests with concurrent readers/writers across modes
  - [ ] 9.10 Implement correctness tests for global invariants enforcement

- [ ] 10.0 Documentation
  - [ ] 10.1 Document MVCC Coordinator architecture and design
  - [ ] 10.2 Document unified timestamp service with atomic counters
  - [ ] 10.3 Document cross-mode snapshot composition from individual mode views
  - [ ] 10.4 Document placement policy with hot/cold classification
  - [ ] 10.5 Document migration between modes with automatic mode switching
  - [ ] 10.6 Document shared APIs with minimal interface surface
  - [ ] 10.7 Document global invariants enforcement across all modes
  - [ ] 10.8 Document verification plan with Kani, Loom/Shuttle, Dafny, Lean
  - [ ] 10.9 Document performance characteristics and benchmarks
  - [ ] 10.10 Document integration with all five MVCC modes