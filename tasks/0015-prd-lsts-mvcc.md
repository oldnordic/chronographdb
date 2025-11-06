# GeoGraphDB — LSTS-MVCC (Log-Structured Temporal Slices) PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system needs the LSTS-MVCC (Log-Structured Temporal Slices) mode as part of its five-MVCC architecture. This PRD outlines the implementation of LSTS-MVCC, an append-only temporal slicing approach where the system periodically cuts slices (checkpoints) and maintains roll-forward logs of changes between slices.

## 2. Goals

✅ Implement LSTS-MVCC with append-only temporal slices  
✅ Enable periodic slice cutting (checkpointing) with roll-forward logs  
✅ Support time-travel analytics, reproducible simulation runs, "as-of" reporting  
✅ Provide natural cold/hot tiering with slices → historical store, current logs → hot store  
✅ Reduce GC complexity for very long-running reads and make replayable experiments trivial  
✅ Enable queries that pick nearest slice ≤ snap_ts and replay forward deltas  
✅ Support verification with Lean (slice ⊕ roll-forward equivalence), Dafny (log monotonicity, termination), Kani (log index/bounds), Shuttle (long replay schedules)  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need LSTS-MVCC so I can have time-travel analytics and reproducible simulation runs. |
| As a GeoGraphDB system, I need append-only temporal slices so I can cut checkpoints and maintain roll-forward logs. |
| As a GeoGraphDB client, I need queries that pick nearest slice ≤ snap_ts and replay forward deltas so I can perform "as-of" reporting. |
| As a GeoGraphDB maintainer, I need natural cold/hot tiering so slices go to historical store and current logs go to hot store. |
| As a GeoGraphDB system, I need reduced GC complexity for very long-running reads so replayable experiments are trivial. |
| As a GeoGraphDB developer, I need verification hooks so I can prove correctness with Lean, Dafny, Kani, and Shuttle. |

## 4. Functional Requirements

1. The system must implement append-only temporal slices with periodic checkpointing.
2. The system must maintain roll-forward logs of changes between slices.
3. The system must support time-travel analytics with reproducible simulation runs.
4. The system must enable "as-of" reporting with temporal locality consideration.
5. The system must provide natural cold/hot tiering with slices → historical store, current logs → hot store.
6. The system must reduce GC complexity for very long-running reads.
7. The system must make replayable experiments trivial through log-based replay.
8. The system must support queries that pick nearest slice ≤ snap_ts and replay forward deltas.
9. The system must enable writer appending and background merging to create new slices.
10. The system must ensure octree nodes in a slice are immutable.

## 5. Non-Goals (Out of Scope)

❌ Full spatial index versioning (covered by Tuple-MVCC and A+D-MVCC)  
❌ Generation-based copies (covered by RCU-SI)  
❌ Anchor+Delta versioning (covered by A+D-MVCC)  
❌ Spatial CRDTs with fenced merges (covered by sCRDT-MVCC)  
❌ Distributed MVCC across multiple nodes  
❌ Advanced conflict resolution beyond basic visibility  

## 6. Design Considerations

The LSTS-MVCC implementation will use log-structured temporal slicing with these key components:

**Temporal Slicing**:
- Slice_k = immutable checkpoint
- Log_k..k+1 = append-only change stream
- Writer appends; background merges create Slice_{k+1} and truncate logs
- Octree nodes in a slice are immutable; roll-forward applies only the needed window

**Slice Cutting (Checkpointing)**:
- Periodic checkpoint creation with immutable snapshots
- Background merging of logs to create new slices
- Log truncation after successful merge
- Writer continues appending during merge process

**Roll-Forward Logs**:
- Append-only change streams between slices
- Efficient change tracking for temporal queries
- Background merging to consolidate changes
- Immutable slices with mutable logs

**Query Processing**:
- Pick nearest slice ≤ snap_ts for time-travel queries
- Replay forward deltas for precise temporal views
- Efficient log window selection based on query needs
- Slice ⊕ roll-forward for complete temporal reconstruction

**Tiering Strategy**:
- Natural cold/hot tiering with slices → historical store, logs → hot store
- Reduced GC complexity for long-running reads
- Trivial replayable experiments through log-based replay
- Efficient storage management with tiered approach

## 7. Technical Considerations

- Slice format with immutable checkpoints for temporal queries
- Log format with append-only change streams between slices
- Background merging with log consolidation to create new slices
- Query processing with nearest slice selection and delta replay
- Tiering strategy with cold/hot storage separation
- Integration with existing octree implementation
- Memory mapping compatibility with temporal slices
- Thread safety for concurrent readers and writers
- Garbage collection of obsolete slices and logs
- Verification integration with Lean, Dafny, Kani, and Shuttle

## 8. Success Metrics

- ✅ Append-only temporal slices with periodic checkpointing implemented
- ✅ Roll-forward logs of changes between slices maintained
- ✅ Time-travel analytics with reproducible simulation runs supported
- ✅ Queries that pick nearest slice ≤ snap_ts and replay forward deltas working
- ✅ Natural cold/hot tiering with slices → historical store, logs → hot store
- ✅ Reduced GC complexity for very long-running reads achieved
- ✅ Replayable experiments made trivial through log-based replay
- ✅ Writer appending and background merging to create new slices working
- ✅ Octree nodes in a slice are immutable as required
- ✅ Verification hooks implemented for Lean, Dafny, Kani, and Shuttle

## 9. Open Questions

- How to efficiently cut slices (checkpoints) with minimal overhead?
- What is the optimal log format for append-only change streams?
- How to implement background merging with log consolidation?
- What is the best strategy for nearest slice selection?
- How to efficiently replay forward deltas for temporal queries?
- What is the optimal tiering strategy for cold/hot storage?
- How to reduce GC complexity for long-running reads?
- How to make replayable experiments trivial through log-based replay?
- How to integrate verification hooks with existing testing infrastructure?
- What is the performance impact of slice-based temporal queries?