## Relevant Files

- `src/concurrency/ad_mvcc.rs` - A+D-MVCC implementation with anchor+delta versioning
- `src/concurrency/anchor.rs` - Anchor node implementation with immutable baselines
- `src/concurrency/delta_chain.rs` - Delta chain implementation with timestamped operations
- `src/spatial/octree_ad.rs` - Octree with anchor+delta versioning
- `src/concurrency/reconstruction.rs` - Node reconstruction with visible delta application
- `src/concurrency/compaction.rs` - Background compaction for long delta chains
- `src/storage/historical_store.rs` - Historical store for old anchors
- `src/concurrency/visibility.rs` - Visibility checking for delta application
- `Cargo.toml` - Add verification dependencies (lean, dafny, loom, kani)
- `.github/workflows/ad-mvcc.yml` - CI pipeline for A+D-MVCC testing

### Notes

- What it is: The octree itself is MVCC'd with immutable anchors and per-transaction deltas
- Where to use it: Highly dynamic 3D regions (moving objects, split/merge pressure) where snapshot-correct pathfinding/analytics must see "as-of" geometry
- Core idea: Anchor node (compact immutable baseline for subtree at anchor_ts) + Delta chain (Δ_i = (ts_i, op_i) for child map changes, occupancy, payload refs)
- Reader @ snap_ts reconstructs: anchor ⊕ {Δ_i | ts_i ≤ snap_ts}
- Background compaction folds deltas into fresh anchor when chains get long; old anchors move to historical store
- Why it helps: True snapshot-aware spatial reasoning (VFBS, G3-A*, D3-kNN) without blocking writers
- Plays well with Tuple-MVCC baseline: octree holds topology; attributes stay in Tuple-MVCC
- Verification hooks: Lean (reconstruction = semantics), Dafny (split/merge invariants), Loom (publish/GC races), Kani (delta counters, bounds)

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design anchor+delta versioned octree with immutable anchors and per-transaction deltas
  - [ ] 1.2 Design anchor node with compact immutable baseline at anchor_ts
  - [ ] 1.3 Design delta chain with Δ_i = (ts_i, op_i) for child map changes, occupancy, payload refs
  - [ ] 1.4 Design node reconstruction with anchor ⊕ {Δ_i | ts_i ≤ snap_ts}
  - [ ] 1.5 Design background compaction that folds deltas into fresh anchor when chains get long
  - [ ] 1.6 Design historical store for old anchors and memory management

- [ ] 2.0 Implement A+D-MVCC core
  - [ ] 2.1 Implement anchor node with compact immutable baseline at specific timestamp
  - [ ] 2.2 Implement delta chain with timestamped operations for child map changes
  - [ ] 2.3 Implement delta chain with timestamped operations for occupancy changes
  - [ ] 2.4 Implement delta chain with timestamped operations for payload ref changes
  - [ ] 2.5 Implement node reconstruction by applying visible deltas over nearest anchor
  - [ ] 2.6 Implement visibility checking to determine which deltas to apply

- [ ] 3.0 Implement spatial integration
  - [ ] 3.1 Implement octree with anchor+delta versioning
  - [ ] 3.2 Implement spatial queries that work with versioned octree
  - [ ] 3.3 Implement VFBS algorithm with A+D-MVCC support
  - [ ] 3.4 Implement G3-A* algorithm with A+D-MVCC support
  - [ ] 3.5 Implement D3-kNN algorithm with A+D-MVCC support

- [ ] 4.0 Implement background compaction
  - [ ] 4.1 Implement chain length monitoring for delta chains
  - [ ] 4.2 Implement folding of deltas into fresh anchor when chains get long
  - [ ] 4.3 Implement movement of old anchors to historical store
  - [ ] 4.4 Implement memory management for anchored octree nodes
  - [ ] 4.5 Implement compaction scheduling based on chain length and memory pressure

- [ ] 5.0 Implement storage integration
  - [ ] 5.1 Implement historical store for old anchors
  - [ ] 5.2 Implement memory mapping for versioned octree nodes
  - [ ] 5.3 Implement garbage collection for obsolete anchors and deltas
  - [ ] 5.4 Implement WAL integration for anchor/delta durability
  - [ ] 5.5 Implement compaction persistence to historical store

- [ ] 6.0 Implement verification hooks
  - [ ] 6.1 Implement Lean proofs for reconstruction semantics
  - [ ] 6.2 Implement Dafny specs for split/merge invariants
  - [ ] 6.3 Implement Loom tests for publish/GC races
  - [ ] 6.4 Implement Kani proofs for delta counters and bounds
  - [ ] 6.5 Integrate verification with existing CI pipeline

- [ ] 7.0 Testing and validation
  - [ ] 7.1 Implement unit tests for anchor node operations
  - [ ] 7.2 Implement unit tests for delta chain operations
  - [ ] 7.3 Implement unit tests for node reconstruction
  - [ ] 7.4 Implement unit tests for background compaction
  - [ ] 7.5 Implement integration tests with spatial algorithms (VFBS, G3-A*, D3-kNN)
  - [ ] 7.6 Implement verification tests with Lean, Dafny, Loom, and Kani
  - [ ] 7.7 Implement performance benchmarks for spatial queries
  - [ ] 7.8 Implement stress tests with concurrent readers/writers

- [ ] 8.0 Documentation
  - [ ] 8.1 Document A+D-MVCC architecture and design
  - [ ] 8.2 Document anchor node implementation with immutable baselines
  - [ ] 8.3 Document delta chain implementation with timestamped operations
  - [ ] 8.4 Document node reconstruction with visible delta application
  - [ ] 8.5 Document background compaction and historical store
  - [ ] 8.6 Document verification hooks and proofs
  - [ ] 8.7 Document integration with spatial algorithms (VFBS, G3-A*, D3-kNN)
  - [ ] 8.8 Document performance characteristics and benchmarks