# GeoGraphDB — Tuple-MVCC with Non-Versioned Spatial Index PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system currently implements a basic MVCC foundation but lacks the specific Tuple-MVCC mode with non-versioned spatial index as described in the advanced architecture. This PRD outlines the implementation of Tuple-MVCC, where classic MVCC is applied to rows/properties while the octree/R-tree remains non-versioned. This provides a stable, proven baseline with Postgres-like behavior that serves as the foundation for the other four MVCC modes.

## 2. Goals

✅ Implement Tuple-MVCC with non-versioned spatial index (Bridge MVCC)  
✅ Support row-level MVCC with begin_ts/end_ts for visibility control  
✅ Enable octree/R-tree to point to latest visible tuple versions via stable IDs  
✅ Provide Postgres-like MVCC behavior for property store and metadata tables  
✅ Maintain compatibility with existing storage manager and MVCC foundation  
✅ Enable integration with other MVCC modes (A+D, RCU-SI, LSTS, sCRDT)  
✅ Support verification with Kani (bounds/overflow), Loom/Shuttle (index update interleavings), Dafny (tuple visibility), Lean (snapshot semantics equality)  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need Tuple-MVCC so I can have a stable, proven baseline that's easy to verify and compare against COTS. |
| As a GeoGraphDB system, I need row-level MVCC with begin_ts/end_ts so property store and metadata tables work with Postgres-like behavior. |
| As a GeoGraphDB client, I need octree/R-tree to point to latest visible tuple versions so spatial queries are consistent. |
| As a GeoGraphDB maintainer, I need index updates as side-effects so the system maintains consistency between tuples and spatial index. |
| As a GeoGraphDB system, I need Tuple-MVCC as a fallback path so other, more ambitious MVCC modes have a stable baseline. |
| As a GeoGraphDB developer, I need verification hooks so I can prove correctness with Kani, Loom/Shuttle, Dafny, and Lean. |

## 4. Functional Requirements

1. The system must implement row-level MVCC with begin_ts and end_ts for visibility control.
2. The system must maintain stable IDs for nodes and edges that persist across versions.
3. The system must enable octree/R-tree to point to stable IDs, not versioned tuples.
4. The system must provide visibility checking with `begin_ts ≤ snap_ts < end_ts`.
5. The system must handle index updates as side-effects of tuple versioning.
6. The system must support Postgres-like MVCC behavior for property store.
7. The system must integrate with existing storage manager and MVCC foundation.
8. The system must support verification with Kani, Loom/Shuttle, Dafny, and Lean.
9. The system must provide APIs for tuple creation, deletion, and visibility checking.
10. The system must maintain compatibility with existing graph algorithms.

## 5. Non-Goals (Out of Scope)

❌ Full spatial index versioning (covered by A+D-MVCC)  
❌ Generation-based copies (covered by RCU-SI)  
❌ Log-structured temporal slices (covered by LSTS)  
❌ Spatial CRDTs with fenced merges (covered by sCRDT-MVCC)  
❌ Distributed MVCC across multiple nodes  
❌ Advanced conflict resolution beyond basic visibility  

## 6. Design Considerations

The Tuple-MVCC implementation will use a bridge approach with these key components:

**Row-Level MVCC**: 
- Each row has {id, begin_ts, end_ts, payload} stored in columnar format
- Visibility determined by `begin_ts ≤ snap_ts < end_ts`
- Stable IDs persist across versions for index referencing

**Non-Versioned Spatial Index**:
- Octree/R-tree holds (spatial_key → stable_id) mappings
- During queries, index resolves to stable ID, then visibility check on tuple versions
- Index updates happen as side-effects of tuple versioning

**Tuple Versioning**:
- Insert new row version, then update index pointer as atomic transaction
- End_ts of previous version set to begin_ts of new version
- Tombstones for deleted rows with end_ts set to deletion timestamp

**Snapshot Composition**:
- Readers access data through composed snapshots across all MVCC modes
- Tuple-MVCC provides baseline for property/metadata tables
- Spatial index points to latest visible tuple via stable ID resolution

## 7. Technical Considerations

- Row format with begin_ts/end_ts for visibility control
- Stable ID generation and persistence across versions
- Index update as transaction side-effect with atomicity guarantees
- Visibility checking with timestamp comparison
- Integration with existing storage manager and MVCC foundation
- Memory mapping compatibility with versioned tuples
- Thread safety for concurrent readers and writers
- Garbage collection of obsolete tuple versions
- Verification integration with Kani, Loom/Shuttle, Dafny, and Lean

## 8. Success Metrics

- ✅ Row-level MVCC with begin_ts/end_ts for visibility control implemented
- ✅ Stable IDs persist across versions for index referencing
- ✅ Octree/R-tree points to latest visible tuple versions via stable IDs
- ✅ Index updates happen as side-effects with atomicity guarantees
- ✅ Visibility checking works with `begin_ts ≤ snap_ts < end_ts`
- ✅ Postgres-like MVCC behavior for property store and metadata tables
- ✅ Integration with existing storage manager and MVCC foundation
- ✅ Compatibility with existing graph algorithms maintained
- ✅ Verification hooks implemented for Kani, Loom/Shuttle, Dafny, and Lean

## 9. Open Questions

- How to efficiently generate and manage stable IDs across versions?
- What is the optimal row format for begin_ts/end_ts visibility control?
- How to handle index update side-effects with transaction atomicity?
- What garbage collection strategy works best for obsolete tuple versions?
- How to integrate verification hooks with existing testing infrastructure?
- What is the performance impact of tuple versioning on spatial queries?
- How to handle conflicts between tuple versions and spatial index updates?