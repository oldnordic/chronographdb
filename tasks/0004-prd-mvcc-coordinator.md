# GeoGraphDB — MVCC Coordinator Implementation PRD (v1)

## 1. Introduction/Overview

With all five MVCC modes (Tuple-MVCC, A+D-MVCC, RCU-SI, LSTS-MVCC, sCRDT-MVCC) now complete, this PRD outlines the implementation of the MVCC Coordinator that provides unified timestamp coordination and cross-mode snapshot capabilities. The coordinator manages all five MVCC modes, provides unified epoch services, and enables transactions that span multiple modes for complex spatial-graph queries. This finalizes the complete five-mode MVCC architecture visioned in the original design.

Based on the completed five-mode foundation, this implementation will provide centralized timestamp services, cross-mode snapshot coordination, and unified transaction semantics across all MVCC modes.

## 2. Goals

✅ Implement unified timestamp coordinator for all five MVCC modes  
✅ Provide cross-mode snapshot isolation with consistent global epochs  
✅ Enable transactions that access multiple MVCC modes simultaneously   
✅ Integrate with existing coordinator architecture elements  
✅ Support placement policies for mode selection (Hot → A+D, Cold → RCU-SI, Historical → LSTS, Distributed → sCRDT)  
✅ Implement global garbage collection across all modes  
✅ Optimize for concurrent access to different MVCC modes  
✅ Ensure thread safety across mode boundaries  
✅ Provide unified APIs for mode-agnostic applications  
✅ Enable intelligent mode switching based on query patterns

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB developer, I need unified timestamp coordination so all five MVCC modes maintain consistent time ordering. |
| As a GeoGraphDB system, I need cross-mode snapshots so transactions can access Tuple-MVCC, A+D-MVCC, RCU-SI, LSTS-MVCC, and sCRDT-MVCC with consistent views. |
| As a GeoGraphDB user, I need intelligent mode selection so queries automatically use the appropriate MVCC mode based on their characteristics. |
| As a GeoGraphDB system, I need global garbage collection so obsolete versions are cleaned across all MVCC modes. |
| As a GeoGraphDB client, I need transactional consistency across multiple MVCC modes for complex spatial-graph operations. |
| As a GeoGraphDB administrator, I need unified monitoring of all MVCC mode performance. |
| As a GeoGraphDB system, I need placement policies that route queries to appropriate MVCC modes. |
| As a GeoGraphDB query planner, I need visibility into mode-specific performance characteristics. |

## 4. Functional Requirements

1. The system must provide a unified epoch manager that coordinates timestamps across all five MVCC modes.
2. The system must support cross-mode transactions that access multiple MVCC modes with consistent global snapshor isolation.
3. The system must implement intelligent placement policies that route queries to appropriate MVCC modes (Hot → A+D, Cold → RCU-SI, Historical → LSTS, Distributed → sCRDT, Default → Tuple).
4. The system must provide global garbage collection that can clean obsolete versions across all MVCC modes.
5. The system must maintain backward compatibility with mode-specific access patterns.
6. The system must provide unified APIs that applications can use without specifying a particular MVCC mode.
7. The system must support concurrent access to different MVCC modes without interference.
8. The system must handle mode migration between different MVCC approaches when beneficial.
9. The system must provide transaction commit/abort semantics that span multiple modes.
10. The system must provide performance metrics and telemetry for all MVCC modes.

## 5. Non-Goals (Out of Scope)

❌ Implementing new MVCC modes beyond the five established ones  
❌ Changing existing individual MVCC mode implementations  
❌ Implementing distributed coordination beyond local mode coordination  
❌ Full query planner beyond basic placement policies  
❌ Mode-specific algorithm reimplementation

## 6. Design Considerations

The coordinator will use a unified epoch approach with mode-specific optimizations:

**Centralized Epoch Management**:
- Single atomic timestamp source for all MVCC modes
- Cross-mode epoch tracking and consistency
- Global minimum epoch calculation across all modes
- Unified garbage collection scheduling

**Mode-Agnostic APIs**:
- Single TransactionBuilder interface for all modes
- Automatic mode selection based on query patterns
- Abstract snapshot operations that work across modes
- Unified commit/abort semantics

**Placement Policies**:
- Data temperature: Hot (frequent access) → A+D-MVCC, Cold (infrequent access) → RCU-SI
- Query types: Historical/Temporal → LSTS-MVCC, Distributed → sCRDT-MVCC
- Default: Standard operations → Tuple-MVCC
- Adaptive switching based on access patterns

**Garbage Collection Coordination**:
- Track min active epoch across all modes
- Coordinate cleanup timing to optimize performance
- Prevent individual modes from cleaning versions needed by others
- Ensure safe version removal with global epoch constraints

## 7. Technical Considerations

- Memory management for cross-mode epoch tracking
- Atomic operations for unified timestamp coordination
- Integration with existing individual MVCC mode managers
- Performance impact of coordinator overhead
- Thread safety across mode boundaries
- Global garbage collection without blocking individual modes
- Mode selection algorithms with runtime adaptation
- Cross-mode transaction atomicity with distributed commits
- Backward compatibility with mode-specific APIs
- Telemetry and metrics across all modes

## 8. Success Metrics

- ✅ Unified timestamp coordination working across all five MVCC modes
- ✅ Cross-mode transactions providing consistent global snapshots  
- ✅ Intelligent placement policies routing queries to optimal MVCC modes
- ✅ Global garbage collection cleaning obsolete versions safely
- ✅ Zero performance regression compared to mode-specific operations
- ✅ Thread safety maintained across all mode boundaries
- ✅ 100% compatibility with existing individual MVCC mode functionality
- ✅ Mode selection based on Hot/Cold/temporal/distributed patterns
- ✅ Unified APIs working for mode-agnostic applications
- ✅ Telemetry available for coordinator and all individual modes

## 9. Open Questions

- How to optimize the placement policy decision-making for query mode selection?
- What is the performance overhead of unified coordinator compared to mode-specific access?
- How to handle mode migration when patterns change over time?
- What are the consistency guarantees across different MVCC modes during coordinated operations?
- How to implement distributed mode switching based on application needs?
- How to tune garbage collection coordination for optimal performance?
- How to handle coordinator failover or recovery scenarios?
- How to monitor and alert on cross-mode transaction conflicts?