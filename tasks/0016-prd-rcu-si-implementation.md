# RCU-SI: Read-Copy-Update Snapshot Isolation Implementation PRD

## 1. Introduction/Overview

RCU-SI (Read-Copy-Update Snapshot Isolation) is the second MVCC mode in the five-mode architecture, designed for read-heavy workloads with occasional spatial structure modifications. This mode uses generation-based octree copies where readers access a consistent spatial structure generation while writers update a new generation. The implementation leverages atomic pointer swaps to switch between octree generations, providing maximum spatial consistency during long-running read operations with efficient spatial pruning.

For AMD RDNA3 architecture (RX7900XT), this mode optimizes for workloads with frequent spatial queries but infrequent structural changes.

## 2. Goals

✅ Implement generation-based octree system for read-consistent snapshots  
✅ Enable atomic pointer swapping between octree generations  
✅ Support read-heavy workloads with consistent spatial structure  
✅ Integrate with MVCC coordinator for unified timestamp service  
✅ Optimize for AMD RDNA3 with compute-unit-aligned generations  
✅ Provide spatial consistency across octree generations  
✅ Support garbage collection of obsolete octree generations  
✅ Maintain performance for repeated spatial queries on same generation  
✅ Implement safe generation transitions between spatial updates  
✅ Enable efficient spatial pruning for read-heavy workloads  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB algorithm (VFBFS), I need consistent spatial structure during traversal so I don't see mid-update inconsistencies. |
| As a GeoGraphDB system with read-heavy workloads, I need generation-based isolation so readers see stable octree while writes proceed. |
| As a GeoGraphDB user, I need spatial consistency guarantees so queries return coherent results even with concurrent modifications. |
| As a GeoGraphDB administrator, I need efficient garbage collection of obsolete octree generations. |
| As a GeoGraphDB spatial query, I need 80-95% octant rejection maintained across generations for consistent performance. |
| As a GeoGraphDB user with AMD hardware, I need generation operations optimized for RDNA3 compute units. |
| As a GeoGraphDB developer, I need clear interface between old and new octree generations. |
| As a GeoGraphDB system, I need atomic transitions between octree generations to prevent partial visibility. |

## 4. Functional Requirements

1. The system must implement generation-based octree with atomic pointer management using `ArcSwap` or similar.
2. The system must provide read access to current octree generation without blocking writes to new generations.
3. The system must allow spatial structure updates in new generations while readers use old generations.
4. The system must support atomic pointer swap when generation update completes.
5. The system must implement garbage collection of obsolete octree generations after readers complete.
6. The system must maintain spatial query performance (80-95% octant rejection) across generations.
7. The system must integrate with MVCC coordinator for unified timestamp coordination.
8. The system must provide API for checking generation consistency during queries.
9. The system must handle concurrent queries across different generations safely.
10. The system must optimize for AMD RDNA3 architecture with generation-aligned compute patterns.

## 5. Non-Goals (Out of Scope)

❌ Implementing new spatial algorithms beyond generation management  
❌ Full distributed RCU across multiple nodes  
❌ Complex conflict resolution beyond generation boundaries  
❌ Real-time visualization of generation changes  
❌ GPU-optimized generation transitions  

## 6. Design Considerations

The RCU-SI implementation will use a generation-based octree system:

**Generation-based Octree**:
- Multiple octree generations maintained simultaneously
- Atomic pointer swap on `Arc<Octree>` using `arc-swap` crate
- Active readers track which generation they're using
- Writers create new generations while readers use existing ones

**Generation Lifecycle**:
- Writer creates new octree generation from current state  
- Writer performs spatial updates on new generation
- Writer atomically swaps pointer when generation complete
- Old generation retained until all readers complete
- GC removes obsolete generations when safe

**AMD RDNA3 Optimization**:
- Generation size optimized for compute unit workload distribution
- Wavefront alignment for generation processing
- LDS (Local Data Share) optimization for generation-local operations
- Memory access patterns aligned with HBM2e characteristics

## 7. Technical Considerations

- Atomic pointer management with arc-swap crate for generation transitions
- Memory management for multiple octree generations without excessive allocation
- Reader generation tracking for safe garbage collection
- Performance impact of generation switching during queries
- Thread safety for concurrent generation access
- Garbage collection of obsolete generations without blocking active readers
- AMD-specific optimizations for generation-level operations
- Integration with existing epoch/timestamp system
- Spatial consistency validation across generation boundaries

## 8. Success Metrics

- ✅ Atomic octree generation transitions without partial visibility  
- ✅ Zero reader-writer blocking for read-heavy spatial workloads
- ✅ Consistent spatial structure during long-running traversals 
- ✅ Efficient garbage collection of obsolete generations
- ✅ 80-95% octree pruning maintained across generations
- ✅ Support for 1000+ concurrent readers across different generations
- ✅ Generation creation latency < 10ms for small updates
- ✅ Memory overhead < 20% during generation transitions
- ✅ AMD RDNA3 compute unit utilization > 80% for generation operations
- ✅ Integration with MVCC coordinator for unified timestamps

## 9. Open Questions

- What is the optimal frequency for generation transitions?
- How to handle large spatial structure changes efficiently?
- What are the memory allocation patterns for multi-generation octrees?
- How to optimize for AMD RDNA3 compute characteristics during generation operations?
- What is the garbage collection strategy for multiple generations?
- How to validate spatial consistency across generation boundaries?
- How to handle write-heavy workloads with generation-based approach?
- How to maintain octree balance across generations?