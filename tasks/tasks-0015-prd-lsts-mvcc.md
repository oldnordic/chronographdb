## Relevant Files

- `src/concurrency/lsts_mvcc.rs` - LSTS-MVCC implementation with log-structured temporal slices
- `src/concurrency/slice.rs` - Slice management with immutable checkpoints
- `src/concurrency/log.rs` - Log management with append-only change streams
- `src/spatial/octree_lsts.rs` - Octree with LSTS-MVCC temporal slicing
- `src/concurrency/roll_forward.rs` - Roll-forward with delta replay
- `src/concurrency/checkpoint.rs` - Checkpoint creation with immutable snapshots
- `src/concurrency/background_merge.rs` - Background merging with log consolidation
- `src/storage/historical_tier.rs` - Historical storage tier for slices
- `src/storage/hot_tier.rs` - Hot storage tier for current logs
- `src/concurrency/tiering.rs` - Tiering strategy with cold/hot separation
- `Cargo.toml` - Add verification dependencies (lean, dafny, kani, shuttle)
- `.github/workflows/lsts-mvcc.yml` - CI pipeline for LSTS-MVCC testing

### Notes

- What it is: Append-only temporal slices of the world: every so often you cut a slice (checkpoint), and between slices you keep roll-forward logs of changes. Queries pick the nearest slice ≤ snap_ts and replay forward deltas.
- Where to use it: Time-travel analytics, reproducible simulation runs, "as-of" reporting—when temporal locality matters more than per-node interleavings.
- Core idea: Slice_k = immutable checkpoint; Log_k..k+1 = append-only change stream. Writer appends; background merges create Slice_{k+1} and truncate logs. Octree nodes in a slice are immutable; roll-forward applies only the needed window.
- Why it helps: Natural cold/hot tiering: slices → historical store, current logs → hot store. Reduces GC complexity for very long-running reads and makes replayable experiments trivial.
- Verification hooks: Lean (slice ⊕ roll-forward equivalence), Dafny (log monotonicity, termination), Kani (log index/bounds), Shuttle (long replay schedules).

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design log-structured temporal slicing with append-only slices
  - [ ] 1.2 Design periodic slice cutting (checkpointing) with immutable snapshots
  - [ ] 1.3 Design roll-forward logs with append-only change streams
  - [ ] 1.4 Design time-travel analytics with reproducible simulation runs
  - [ ] 1.5 Design "as-of" reporting with temporal locality consideration
  - [ ] 1.6 Design natural cold/hot tiering with slices → historical store, logs → hot store
  - [ ] 1.7 Design reduced GC complexity for very long-running reads
  - [ ] 1.8 Design replayable experiments through log-based replay
  - [ ] 1.9 Design queries that pick nearest slice ≤ snap_ts and replay forward deltas
  - [ ] 1.10 Design writer appending and background merging to create new slices
  - [ ] 1.11 Design octree nodes in a slice to be immutable

- [ ] 2.0 Implement LSTS-MVCC core
  - [ ] 2.1 Implement slice format with immutable checkpoints for temporal queries
  - [ ] 2.2 Implement log format with append-only change streams between slices
  - [ ] 2.3 Implement background merging with log consolidation to create new slices
  - [ ] 2.4 Implement log truncation after successful merge
  - [ ] 2.5 Implement writer continuing to append during merge process
  - [ ] 2.6 Implement slice cutting (checkpointing) with minimal overhead
  - [ ] 2.7 Implement roll-forward with delta replay for temporal queries
  - [ ] 2.8 Implement nearest slice selection for time-travel queries
  - [ ] 2.9 Implement delta replay for precise temporal views
  - [ ] 2.10 Implement log window selection based on query needs
  - [ ] 2.11 Implement slice ⊕ roll-forward for complete temporal reconstruction

- [ ] 3.0 Implement tiering strategy
  - [ ] 3.1 Implement natural cold/hot tiering with slices → historical store, logs → hot store
  - [ ] 3.2 Implement reduced GC complexity for very long-running reads
  - [ ] 3.3 Implement replayable experiments through log-based replay
  - [ ] 3.4 Implement efficient storage management with tiered approach
  - [ ] 3.5 Implement cost-based tiering decisions for optimal performance

- [ ] 4.0 Implement spatial integration
  - [ ] 4.1 Implement octree with LSTS-MVCC temporal slicing
  - [ ] 4.2 Implement spatial queries that work with temporal slices
  - [ ] 4.3 Implement time-travel analytics with reproducible simulation runs
  - [ ] 4.4 Implement "as-of" reporting with temporal locality consideration
  - [ ] 4.5 Implement temporal query processing with slice selection and delta replay

- [ ] 5.0 Implement storage integration
  - [ ] 5.1 Implement historical storage tier for slices
  - [ ] 5.2 Implement hot storage tier for current logs
  - [ ] 5.3 Implement memory mapping for temporal slices and logs
  - [ ] 5.4 Implement garbage collection for obsolete slices and logs
  - [ ] 5.5 Implement WAL integration for slice and log durability
  - [ ] 5.6 Implement compaction for slice and log consolidation

- [ ] 6.0 Implement verification hooks
  - [ ] 6.1 Implement Lean proofs for slice ⊕ roll-forward equivalence
  - [ ] 6.2 Implement Dafny specs for log monotonicity and termination
  - [ ] 6.3 Implement Kani proofs for log index/bounds safety
  - [ ] 6.4 Implement Shuttle tests for long replay schedules
  - [ ] 6.5 Integrate verification with existing CI pipeline

- [ ] 7.0 Testing and validation
  - [ ] 7.1 Implement unit tests for slice management
  - [ ] 7.2 Implement unit tests for log management
  - [ ] 7.3 Implement unit tests for roll-forward with delta replay
  - [ ] 7.4 Implement unit tests for checkpoint creation
  - [ ] 7.5 Implement unit tests for background merging
  - [ ] 7.6 Implement unit tests for tiering strategy
  - [ ] 7.7 Implement integration tests with temporal queries
  - [ ] 7.8 Implement verification tests with Lean, Dafny, Kani, and Shuttle
  - [ ] 7.9 Implement performance benchmarks for time-travel queries
  - [ ] 7.10 Implement stress tests with concurrent readers/writers

- [ ] 8.0 Documentation
  - [ ] 8.1 Document LSTS-MVCC architecture and design
  - [ ] 8.2 Document slice management with immutable checkpoints
  - [ ] 8.3 Document log management with append-only change streams
  - [ ] 8.4 Document roll-forward with delta replay for temporal queries
  - [ ] 8.5 Document checkpoint creation with immutable snapshots
  - [ ] 8.6 Document background merging with log consolidation
  - [ ] 8.7 Document tiering strategy with cold/hot separation
  - [ ] 8.8 Document verification hooks and proofs
  - [ ] 8.9 Document performance characteristics and benchmarks