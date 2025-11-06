# GeoGraphDB — MVCC Coordinator PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system needs a coordinator that manages all five MVCC modes (Tuple-MVCC, A+D-MVCC, RCU-SI, LSTS-MVCC, sCRDT-MVCC) with a unified timestamp/epoch service and shared invariants. This PRD outlines the implementation of the MVCC Coordinator that ensures all modes work together coherently.

## 2. Goals

✅ Implement MVCC Coordinator with unified timestamp/epoch service  
✅ Enable all five modes to consume begin_ts/end_ts (or gen_id) from same coordinator  
✅ Support cross-mode snapshot: A transaction @ snap_ts reads across all MVCC modes  
✅ Implement placement policy: Hot → A+D, Cold → RCU-SI, Historical → LSTS, Edge → sCRDT  
✅ Enable migration between modes: A+D → LSTS, RCU-SI → A+D, sCRDT → Tuple-MVCC+A+D  
✅ Provide minimal APIs & invariants shared across all modes  
✅ Support verification with Kani, Loom/Shuttle, Dafny, Lean across all modes  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need MVCC Coordinator so all five modes work together coherently. |
| As a GeoGraphDB system, I need unified timestamp/epoch service so all modes consume begin_ts/end_ts (or gen_id) from same coordinator. |
| As a GeoGraphDB client, I need cross-mode snapshot so transaction @ snap_ts reads across all MVCC modes. |
| As a GeoGraphDB system, I need placement policy so Hot → A+D, Cold → RCU-SI, Historical → LSTS, Edge → sCRDT. |
| As a GeoGraphDB maintainer, I need migration between modes so A+D → LSTS, RCU-SI → A+D, sCRDT → Tuple-MVCC+A+D. |
| As a GeoGraphDB developer, I need minimal APIs & invariants shared across all modes. |
| As a GeoGraphDB system, I need verification support so I can prove correctness with Kani, Loom/Shuttle, Dafny, Lean. |

## 4. Functional Requirements

1. The system must implement MVCC Coordinator with unified timestamp/epoch service.
2. The system must enable all five modes to consume begin_ts/end_ts (or gen_id) from same coordinator.
3. The system must support cross-mode snapshot: A transaction @ snap_ts reads across all MVCC modes.
4. The system must implement placement policy: Hot → A+D, Cold → RCU-SI, Historical → LSTS, Edge → sCRDT.
5. The system must enable migration between modes: A+D → LSTS, RCU-SI → A+D, sCRDT → Tuple-MVCC+A+D.
6. The system must provide minimal APIs & invariants shared across all modes.
7. The system must support verification with Kani, Loom/Shuttle, Dafny, Lean across all modes.
8. The system must ensure visibility: begin_ts ≤ snap_ts < end_ts across all records/nodes/slices.
9. The system must ensure monotonic publish: gen/anchor publication is atomic and ordered.
10. The system must ensure bounded reconstruction: A+D and LSTS guarantee upper bounds (delta chain length / log window).
11. The system must ensure convergence at fences: sCRDT merges are idempotent & deterministic.

## 5. Non-Goals (Out of Scope)

❌ Implementing individual MVCC modes (already covered in separate PRDs)  
❌ Full distributed coordination (beyond unified timestamp service)  
❌ Advanced conflict resolution beyond basic visibility  
❌ Complex migration policies beyond simple hot/cold classification  

## 6. Design Considerations

The MVCC Coordinator implementation will use these key components:

**Unified Timestamp Service**:
- Single timestamp/epoch service: All modes consume begin_ts/end_ts (or gen_id) from the same coordinator
- Atomic timestamp generation with global ordering
- Transaction ID assignment with epoch-based sequencing
- Reader registration for safe garbage collection

**Cross-Mode Snapshot**:
- Transaction @ snap_ts reads: tuples via Tuple-MVCC, hot spatial via A+D or RCU-SI, global "time" via LSTS, federated inputs via sCRDT fenced merge
- Consistent view across all MVCC modes
- Visibility control with global invariants
- Snapshot composition from multiple mode views

**Placement Policy**:
- Hot, churning voxels → A+D-MVCC
- Mostly static tiles → RCU-SI
- Historical/time-travel → LSTS-MVCC
- Attributes/metadata → Tuple-MVCC
- Edge/federated edits → sCRDT-MVCC → fenced merges

**Migration Between Modes**:
- A+D subtree that cools → compact into LSTS slice
- RCU-SI subtree that heats up → switch to A+D on next publish
- Edge CRDT merges materialize as Tuple-MVCC + A+D commits

**Shared APIs & Invariants**:
- begin_tx() → tx_id, begin_ts
- read_snapshot(snap_ts) → view (mode-composed)
- write(delta) → staged
- commit(tx_id) → end_ts (enforces happens-before across modes)
- Global invariants: Visibility, Monotonic publish, Bounded reconstruction, Convergence at fences

## 7. Technical Considerations

- Unified timestamp service with atomic counters
- Cross-mode snapshot composition from individual mode views
- Placement policy with hot/cold classification
- Migration between modes with automatic mode switching
- Shared APIs with minimal interface surface
- Global invariants enforcement across all modes
- Integration with existing MVCC mode implementations
- Memory mapping compatibility with cross-mode snapshots
- Thread safety for concurrent readers and writers
- Garbage collection of obsolete snapshots and epochs
- Verification integration with Kani, Loom/Shuttle, Dafny, Lean

## 8. Success Metrics

- ✅ MVCC Coordinator with unified timestamp/epoch service implemented
- ✅ All five modes consume begin_ts/end_ts (or gen_id) from same coordinator
- ✅ Cross-mode snapshot: transaction @ snap_ts reads across all MVCC modes
- ✅ Placement policy: Hot → A+D, Cold → RCU-SI, Historical → LSTS, Edge → sCRDT
- ✅ Migration between modes: A+D → LSTS, RCU-SI → A+D, sCRDT → Tuple-MVCC+A+D
- ✅ Minimal APIs & invariants shared across all modes
- ✅ Verification support with Kani, Loom/Shuttle, Dafny, Lean across all modes
- ✅ Visibility: begin_ts ≤ snap_ts < end_ts across all records/nodes/slices
- ✅ Monotonic publish: gen/anchor publication is atomic and ordered
- ✅ Bounded reconstruction: A+D and LSTS guarantee upper bounds
- ✅ Convergence at fences: sCRDT merges are idempotent & deterministic

## 9. Open Questions

- How to efficiently coordinate timestamps across all five MVCC modes?
- What is the optimal cross-mode snapshot composition strategy?
- How to implement placement policy with hot/cold classification?
- What migration triggers work best for mode switching?
- How to enforce global invariants across all MVCC modes?
- How to integrate verification hooks with existing testing infrastructure?
- What is the performance impact of cross-mode coordination?
- How to handle conflicts between different MVCC mode policies?