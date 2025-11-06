# GeoGraphDB — A+D-MVCC (Anchor+Delta Versioned Octree) PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system needs the A+D-MVCC (Anchor+Delta Versioned Octree) mode as part of its five-MVCC architecture. This PRD outlines the implementation of A+D-MVCC, where the octree itself is MVCC'd with immutable anchors and per-transaction deltas. Readers reconstruct a node state by applying visible deltas over the nearest anchor.

## 2. Goals

✅ Implement A+D-MVCC with immutable anchors and per-transaction deltas  
✅ Enable readers to reconstruct node state by applying visible deltas over nearest anchor  
✅ Support highly dynamic 3D regions with snapshot-correct pathfinding/analytics  
✅ Provide true snapshot-aware spatial reasoning without blocking writers  
✅ Integrate with Tuple-MVCC baseline where octree holds topology and attributes stay in Tuple-MVCC  
✅ Enable verification with Lean (reconstruction semantics), Dafny (split/merge invariants), Loom (publish/GC races), Kani (delta counters, bounds)  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need A+D-MVCC so I can enable true snapshot-aware spatial reasoning without blocking writers. |
| As a GeoGraphDB system, I need anchor+delta versioned octree so highly dynamic 3D regions work with snapshot-correct pathfinding/analytics. |
| As a GeoGraphDB client, I need to reconstruct node state by applying visible deltas over nearest anchor so I can see "as-of" geometry. |
| As a GeoGraphDB maintainer, I need background compaction that folds deltas into fresh anchors so long delta chains are avoided. |
| As a GeoGraphDB system, I need old anchors to move to historical store so memory usage is managed. |
| As a GeoGraphDB developer, I need verification hooks so I can prove correctness with Lean, Dafny, Loom, and Kani. |

## 4. Functional Requirements

1. The system must implement anchor+delta versioned octree with immutable anchors and per-transaction deltas.
2. The system must enable readers to reconstruct node state by applying visible deltas over nearest anchor.
3. The system must support highly dynamic 3D regions with snapshot-correct pathfinding/analytics.
4. The system must provide true snapshot-aware spatial reasoning without blocking writers.
5. The system must integrate with Tuple-MVCC where octree holds topology and attributes stay in Tuple-MVCC.
6. The system must support background compaction that folds deltas into fresh anchors when chains get long.
7. The system must move old anchors to historical store for memory management.
8. The system must enable verification with Lean, Dafny, Loom, and Kani.
9. The system must provide APIs for anchor creation, delta application, and node reconstruction.
10. The system must maintain compatibility with existing spatial algorithms.

## 5. Non-Goals (Out of Scope)

❌ Full spatial index versioning (already covered by Tuple-MVCC)  
❌ Generation-based copies (covered by RCU-SI)  
❌ Log-structured temporal slices (covered by LSTS)  
❌ Spatial CRDTs with fenced merges (covered by sCRDT-MVCC)  
❌ Distributed MVCC across multiple nodes  
❌ Advanced conflict resolution beyond basic visibility  

## 6. Design Considerations

The A+D-MVCC implementation will use anchor+delta versioning with these key components:

**Anchor Node**:
- Compact immutable baseline for a subtree at anchor_ts
- Stored in columnar format with efficient memory access
- Contains topology information for spatial queries
- Used as starting point for node reconstruction

**Delta Chain**:
- Δ_i = (ts_i, op_i) for child map changes (insert/remove/move), occupancy, payload refs
- Per-transaction deltas stored separately from anchors
- Applied in timestamp order to reconstruct node state
- Efficiently pruned based on visibility

**Node Reconstruction**:
- Reader @ snap_ts reconstructs: anchor ⊕ {Δ_i | ts_i ≤ snap_ts}
- Uses visibility checking to determine which deltas to apply
- Provides consistent view of octree as of specific timestamp
- Maintains spatial query performance

**Background Compaction**:
- Folds deltas into fresh anchor when chains get long
- Creates new anchor with consolidated state
- Moves old anchors to historical store
- Maintains memory efficiency with bounded delta chains

## 7. Technical Considerations

- Anchor format with immutable baseline at specific timestamp
- Delta format with timestamp and operation information
- Node reconstruction with visibility-based delta application
- Background compaction with chain length monitoring
- Historical store for old anchors and memory management
- Integration with existing octree implementation
- Memory mapping compatibility with versioned anchors/deltas
- Thread safety for concurrent readers and writers
- Garbage collection of obsolete anchors and deltas
- Verification integration with Lean, Dafny, Loom, and Kani

## 8. Success Metrics

- ✅ Anchor+delta versioned octree with immutable anchors and per-transaction deltas implemented
- ✅ Node state reconstruction by applying visible deltas over nearest anchor
- ✅ Highly dynamic 3D regions support snapshot-correct pathfinding/analytics
- ✅ True snapshot-aware spatial reasoning without blocking writers
- ✅ Integration with Tuple-MVCC baseline (octree=topology, attributes=Tuple-MVCC)
- ✅ Background compaction that folds deltas into fresh anchors when chains get long
- ✅ Old anchors moved to historical store for memory management
- ✅ Verification hooks implemented for Lean, Dafny, Loom, and Kani
- ✅ APIs for anchor creation, delta application, and node reconstruction
- ✅ Compatibility with existing spatial algorithms maintained

## 9. Open Questions

- How to efficiently store and retrieve anchors and deltas?
- What is the optimal delta format for child map changes?
- How to monitor delta chain length for background compaction?
- What is the best strategy for historical store management?
- How to integrate verification hooks with existing testing infrastructure?
- What is the performance impact of delta application on spatial queries?
- How to handle conflicts between concurrent anchor creations?