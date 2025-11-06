## Relevant Files

- `src/concurrency/scrdt_mvcc.rs` - sCRDT-MVCC implementation with Spatial CRDTs and Fenced Merges
- `src/concurrency/crdt.rs` - CRDT implementation for spatial occupancy/tags
- `src/concurrency/edge_partition.rs` - Edge partition management with federated sites
- `src/spatial/octree_scrdt.rs` - Octree with sCRDT-MVCC spatial operations
- `src/concurrency/fenced_merge.rs` - Fenced merge with global timestamp assignment
- `src/concurrency/conflict_resolution.rs` - Conflict resolution with CRDT rules and domain escalation
- `src/concurrency/sync_protocol.rs` - Sync protocols for eventual consistency
- `src/storage/federated_store.rs` - Federated storage with edge/core integration
- `src/concurrency/clock.rs` - Clock math for causal consistency
- `Cargo.toml` - Add verification dependencies (lean, dafny, kani, shuttle)
- `.github/workflows/scrdt-mvcc.yml` - CI pipeline for sCRDT-MVCC testing

### Notes

- What it is: CRDTs for spatial occupancy/tags in edge partitions (e.g., robots, remote sites) that sync eventually, then merge into the strong core at fences (barriers with global timestamps).
- Where to use it: Federated sites, intermittently connected agents, or massive multi-writer regions where you tolerate brief divergence but need deterministic reconciliation.
- Core idea: Per-region state CRDTs (e.g., LWW-element-set for occupancy, OR-maps for labels) capture edits with causal clocks. Periodic fenced merge: assign a merge_ts, transform CRDT state into core transactions that commit atomically, producing a consistent snapshot across all other MVCC modes.
- Conflicts resolved by CRDT rules; geometric conflicts (overlaps) escalated to domain rules.
- Why it helps: Lets the platform scale beyond a single consistent box while preserving eventual→strong semantics at merge points. Integration point for OAKN/SSRS3D/VFBS running at the edge.
- Verification hooks: Lean (CRDT convergence), Dafny (merge fence invariants), Kani (clock math), Shuttle (merge storms).

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design sCRDT-MVCC with Conflict-free Replicated Data Types for spatial operations
  - [ ] 1.2 Design CRDTs for spatial occupancy/tags in edge partitions with eventual sync
  - [ ] 1.3 Design edge partitions with federated sites and intermittent connectivity
  - [ ] 1.4 Design fenced merges that assign merge_ts and transform CRDT state into core transactions
  - [ ] 1.5 Design conflict resolution with CRDT rules and geometric conflict escalation
  - [ ] 1.6 Design sync protocols for eventual consistency between federated sites
  - [ ] 1.7 Design integration point for OAKN/SSRS3D/VFBS running at the edge
  - [ ] 1.8 Design verification hooks for Lean, Dafny, Kani, and Shuttle

- [ ] 2.0 Implement sCRDT-MVCC core
  - [ ] 2.1 Implement CRDT format with spatial occupancy and tags
  - [ ] 2.2 Implement edge partition management with federated sites
  - [ ] 2.3 Implement fenced merge with global timestamp assignment
  - [ ] 2.4 Implement conflict resolution with CRDT rules and domain escalation
  - [ ] 5. Implement sync protocols for eventual consistency
  - [ ] 2.6 Implement integration with existing spatial algorithms
  - [ ] 2.7 Implement memory mapping compatibility with CRDT state
  - [ ] 2.8 Implement thread safety for concurrent operations

- [ ] 3.0 Implement Spatial CRDTs
  - [ ] 3.1 Implement LWW-element-set for spatial occupancy
  - [ ] 3.2 Implement OR-maps for spatial labels/tags
  - [ ] 3.3 Implement causal clocks for edit capture
  - [ ] 3.4 Implement eventual consistency within edge partitions
  - [ ] 3.5 Implement efficient sync between federated sites
  - [ ] 3.6 Implement conflict resolution through CRDT rules
  - [ ] 3.7 Implement geometric conflict escalation to domain rules
  - [ ] 3.8 Implement deterministic reconciliation at merge points

- [ ] 4.0 Implement Edge Partitions
  - [ ] 4.1 Implement federated sites with intermittent connectivity
  - [ ] 4.2 Implement multi-writer regions with brief divergence tolerance
  - [ ] 4.3 Implement local CRDT state maintenance per partition
  - [ ] 4.4 Implement sync protocols for eventual consistency
  - [ ] 4.5 Implement periodic fenced merge scheduling
  - [ ] 4.6 Implement merge point with global timestamps
  - [ ] 4.7 Implement seamless operation between edge and core modes
  - [ ] 4.8 Implement support for intermittent connectivity

- [ ] 5.0 Implement Fenced Merges
  - [ ] 5.1 Implement periodic fenced merge with merge_ts assignment
  - [ ] 5.2 Implement CRDT state transformation into core transactions
  - [ ] 5.3 Implement atomic commit of consolidated changes
  - [ ] 5.4 Implement consistent snapshot production across all MVCC modes
  - [ ] 5.5 Implement barrier with global timestamps for synchronization
  - [ ] 5.6 Implement deterministic reconciliation at merge points
  - [ ] 5.7 Implement eventual→strong semantics preservation
  - [ ] 5.8 Implement conflict resolution during merge process

- [ ] 6.0 Implement Conflict Resolution
  - [ ] 6.1 Implement conflicts resolved by CRDT rules (e.g., LWW, OR, etc.)
  - [ ] 6.2 Implement geometric conflicts (overlaps) escalated to domain rules
  - [ ] 6.3 Implement deterministic reconciliation at merge points
  - [ ] 6.4 Implement eventual→strong semantics preservation
  - [ ] 6.5 Implement conflict detection with causal clocks
  - [ ] 6.6 Implement resolution strategies for different conflict types
  - [ ] 6.7 Implement domain rule escalation for geometric conflicts
  - [ ] 6.8 Implement consistency verification after resolution

- [ ] 7.0 Implement Integration Points
  - [ ] 7.1 Implement integration with OAKN running at the edge
  - [ ] 7.2 Implement integration with SSRS3D running at the edge
  - [ ] 7.3 Implement integration with VFBS running at the edge
  - [ ] 7.4 Implement federation with core database through merge points
  - [ ] 7.5 Implement seamless operation between edge and core modes
  - [ ] 7.6 Implement support for intermittent connectivity
  - [ ] 7.7 Implement edge/core data synchronization
  - [ ] 7.8 Implement distributed transaction coordination

- [ ] 8.0 Implement Storage Integration
  - [ ] 8.1 Implement federated storage with edge/core integration
  - [ ] 8.2 Implement memory mapping for CRDT state
  - [ ] 8.3 Implement garbage collection for obsolete CRDT states
  - [ ] 8.4 Implement WAL integration for CRDT durability
  - [ ] 8.5 Implement compaction for CRDT state consolidation
  - [ ] 8.6 Implement edge/core storage synchronization
  - [ ] 8.7 Implement distributed storage management
  - [ ] 8.8 Implement fault tolerance for federated storage

- [ ] 9.0 Implement Verification Hooks
  - [ ] 9.1 Implement Lean proofs for CRDT convergence
  - [ ] 9.2 Implement Dafny specs for merge fence invariants
  - [ ] 9.3 Implement Kani proofs for clock math
  - [ ] 9.4 Implement Shuttle tests for merge storms
  - [ ] 9.5 Integrate verification with existing CI pipeline
  - [ ] 9.6 Implement formal verification strategies (Lean, Kani, Dafny)
  - [ ] 9.7 Implement model checking with Kani for safety properties
  - [ ] 9.8 Implement specification checking with Dafny for contracts

- [ ] 10.0 Testing and validation
  - [ ] 10.1 Implement unit tests for CRDT operations
  - [ ] 10.2 Implement unit tests for edge partition management
  - [ ] 10.3 Implement unit tests for fenced merge operations
  - [ ] 10.4 Implement unit tests for conflict resolution
  - [ ] 10.5 Implement unit tests for sync protocols
  - [ ] 10.6 Implement unit tests for edge/core integration
  - [ ] 10.7 Implement integration tests with federated sites
  - [ ] 10.8 Implement verification tests with Lean, Dafny, Kani, and Shuttle
  - [ ] 10.9 Implement performance benchmarks for federated operations
  - [ ] 10.10 Implement stress tests with concurrent readers/writers
  - [ ] 10.11 Implement network partition tests with intermittent connectivity
  - [ ] 10.12 Implement merge storm tests with high-concurrency scenarios
  - [ ] 10.13 Implement fault tolerance tests with node failures

- [ ] 11.0 Documentation
  - [ ] 11.1 Document sCRDT-MVCC architecture and design
  - [ ] 11.2 Document CRDT implementation with spatial occupancy/tags
  - [ ] 11.3 Document edge partition management with federated sites
  - [ ] 11.4 Document fenced merge with global timestamp assignment
  - [ ] 11.5 Document conflict resolution with CRDT rules and domain escalation
  - [ ] 11.6 Document sync protocols for eventual consistency
  - [ ] 11.7 Document integration with OAKN/SSRS3D/VFBS at the edge
  - [ ] 11.8 Document verification hooks and formal proofs
  - [ ] 11.9 Document performance characteristics and benchmarks
  - [ ] 11.10 Document fault tolerance and recovery mechanisms
  - [ ] 11.11 Document distributed transaction coordination
  - [ ] 11.12 Document edge/core data synchronization