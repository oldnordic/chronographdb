# GeoGraphDB — sCRDT-MVCC (Spatial CRDTs with Fenced Merges) PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system needs the sCRDT-MVCC (Spatial CRDTs with Fenced Merges) mode as part of its five-MVCC architecture. This PRD outlines the implementation of sCRDT-MVCC, which uses Conflict-free Replicated Data Types (CRDTs) for spatial occupancy/tags in edge partitions that sync eventually, then merge into the strong core at fences (barriers with global timestamps).

## 2. Goals

✅ Implement sCRDT-MVCC with Conflict-free Replicated Data Types for spatial operations  
✅ Enable CRDTs for spatial occupancy/tags in edge partitions with eventual sync  
✅ Support fenced merges that assign merge_ts and transform CRDT state into core transactions  
✅ Provide deterministic reconciliation with conflicts resolved by CRDT rules  
✅ Enable escalation of geometric conflicts to domain rules  
✅ Allow the platform to scale beyond a single consistent box while preserving eventual→strong semantics  
✅ Enable integration point for OAKN/SSRS3D/VFBS running at the edge  
✅ Support verification with Lean (CRDT convergence), Dafny (merge fence invariants), Kani (clock math), Shuttle (merge storms)  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need sCRDT-MVCC so I can scale beyond a single consistent box while preserving eventual→strong semantics. |
| As a GeoGraphDB system, I need CRDTs for spatial occupancy/tags in edge partitions so they sync eventually and merge into the strong core. |
| As a GeoGraphDB client, I need fenced merges that assign merge_ts and transform CRDT state into core transactions so I get deterministic reconciliation. |
| As a GeoGraphDB maintainer, I need conflicts resolved by CRDT rules so geometric conflicts can be escalated to domain rules. |
| As a GeoGraphDB system, I need integration point for OAKN/SSRS3D/VFBS running at the edge so federated sites work seamlessly. |
| As a GeoGraphDB developer, I need verification hooks so I can prove correctness with Lean, Dafny, Kani, and Shuttle. |

## 4. Functional Requirements

1. The system must implement sCRDT-MVCC with Conflict-free Replicated Data Types for spatial operations.
2. The system must enable CRDTs for spatial occupancy/tags in edge partitions with eventual sync.
3. The system must support fenced merges that assign merge_ts and transform CRDT state into core transactions.
4. The system must provide deterministic reconciliation with conflicts resolved by CRDT rules.
5. The system must escalate geometric conflicts to domain rules when needed.
6. The system must allow the platform to scale beyond a single consistent box while preserving eventual→strong semantics.
7. The system must enable integration point for OAKN/SSRS3D/VFBS running at the edge.
8. The system must support verification with Lean (CRDT convergence), Dafny (merge fence invariants), Kani (clock math), Shuttle (merge storms).
9. The system must provide APIs for CRDT creation, sync, and fenced merging.
10. The system must maintain compatibility with existing spatial algorithms.

## 5. Non-Goals (Out of Scope)

❌ Full spatial index versioning (covered by Tuple-MVCC and A+D-MVCC)  
❌ Generation-based copies (covered by RCU-SI)  
❌ Log-structured temporal slices (covered by LSTS)  
❌ Anchor+Delta versioning (covered by A+D-MVCC)  
❌ Distributed MVCC across multiple nodes (beyond edge partitions)  
❌ Advanced conflict resolution beyond basic CRDT rules  

## 6. Design Considerations

The sCRDT-MVCC implementation will use Conflict-free Replicated Data Types with these key components:

**Spatial CRDTs**:
- Per-region state CRDTs (e.g., LWW-element-set for occupancy, OR-maps for labels) capture edits with causal clocks
- Eventual consistency within edge partitions
- Efficient sync between federated sites
- Conflict resolution through CRDT rules

**Edge Partitions**:
- Federated sites, intermittently connected agents, or massive multi-writer regions
- Tolerance for brief divergence with deterministic reconciliation
- Local CRDT state maintained per partition
- Sync protocols for eventual consistency

**Fenced Merges**:
- Periodic fenced merge: assign a merge_ts, transform CRDT state into core transactions
- Atomic commit of consolidated changes
- Production of consistent snapshot across all other MVCC modes
- Barrier with global timestamps for synchronization

**Conflict Resolution**:
- Conflicts resolved by CRDT rules (e.g., LWW, OR, etc.)
- Geometric conflicts (overlaps) escalated to domain rules
- Deterministic reconciliation at merge points
- Eventual→strong semantics preservation

**Integration Points**:
- Integration with OAKN/SSRS3D/VFBS running at the edge
- Federation with core database through merge points
- Seamless operation between edge and core modes
- Support for intermittent connectivity

## 7. Technical Considerations

- CRDT format with spatial occupancy and tags
- Edge partition management with federated sites
- Fenced merge with global timestamp assignment
- Conflict resolution with CRDT rules and domain escalation
- Sync protocols for eventual consistency
- Integration with existing spatial algorithms
- Memory mapping compatibility with CRDT state
- Thread safety for concurrent operations
- Garbage collection of obsolete CRDT states
- Verification integration with Lean, Dafny, Kani, and Shuttle

## 8. Success Metrics

- ✅ sCRDT-MVCC with Conflict-free Replicated Data Types for spatial operations implemented
- ✅ CRDTs for spatial occupancy/tags in edge partitions with eventual sync
- ✅ Fenced merges that assign merge_ts and transform CRDT state into core transactions
- ✅ Deterministic reconciliation with conflicts resolved by CRDT rules
- ✅ Escalation of geometric conflicts to domain rules when needed
- ✅ Platform scaling beyond single consistent box with eventual→strong semantics
- ✅ Integration point for OAKN/SSRS3D/VFBS running at the edge
- ✅ Verification hooks implemented for Lean, Dafny, Kani, and Shuttle
- ✅ APIs for CRDT creation, sync, and fenced merging
- ✅ Compatibility with existing spatial algorithms maintained

## 9. Open Questions

- What CRDT types work best for spatial occupancy and tags?
- How to efficiently sync between federated sites with intermittent connectivity?
- What is the optimal fenced merge frequency for performance?
- How to handle geometric conflicts with domain rules?
- What sync protocols provide best eventual consistency?
- How to integrate with OAKN/SSRS3D/VFBS at the edge?
- How to verify CRDT convergence with Lean?
- What merge fence invariants to specify with Dafny?
- How to validate clock math with Kani?
- How to test merge storms with Shuttle?