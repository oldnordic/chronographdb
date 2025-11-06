# GeoGraphDB — OAKN Implementation PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system currently lacks the Octree-Accelerated k-Hop Neighborhood algorithm (OAKN) described in the architecture document. This PRD outlines the implementation of OAKN to efficiently answer queries like "Find all nodes up to k hops away from a starting node s, but only within a spherical radius R." The algorithm leverages the Octree spatial index to massively prune the search space, achieving 80-95% octant rejection for localized queries.

Based on research findings, this implementation will incorporate 3D-native spatial indexing, allocation optimization, and formal verification strategies.

## 2. Goals

✅ Document OAKN algorithm requirements and octree-based pruning approach  
⚠️ **PENDING**: Implement OAKN algorithm for efficient k-hop neighborhood queries  
⚠️ **PENDING**: Achieve 80-95% octant rejection for localized spatial queries  
⚠️ **PENDING**: Process only relevant octants during traversal for massive pruning  
⚠️ **PENDING**: Optimize for memory allocation with SmallVec and pre-allocated pools  
⚠️ **PENDING**: Enable parallel processing with Rayon for large-scale queries  
⚠️ **PENDING**: Integrate with existing storage manager and MVCC  
⚠️ **PENDING**: Include formal verification strategies (Lean, Kani, Dafny)  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB algorithm, I need to prune octants outside a query sphere so OAKN achieves massive optimization over classic k-hop. |
| As a GeoGraphDB system, I need to process only relevant octants during traversal so CPU cycles are not wasted. |
| As a GeoGraphDB user, I need localized k-hop queries to run fast so large graphs remain responsive. |
| As a GeoGraphDB developer, I need allocation optimization so memory pressure remains low during queries. |
| As a GeoGraphDB system, I need parallel processing so OAKN scales to multi-core systems. |
| As a GeoGraphDB maintainer, I need formal verification so query correctness is mathematically guaranteed. |

## 4. Functional Requirements

1. The system must implement the OAKN algorithm for k-hop neighborhood queries within spatial bounds.
2. The system must use Octree spatial indexing to prune irrelevant octants and nodes.
3. The system must achieve 80-95% octant rejection for localized spherical queries.
4. The system must process only nodes within the query sphere during k-hop traversal.
5. The system must optimize memory allocation using SmallVec and pre-allocated pools.
6. The system must enable parallel processing using Rayon for large-scale queries.
7. The system must integrate with existing storage manager for node access.
8. The system must work with MVCC snapshots for consistent reads.
9. The system must support formal verification with Lean proofs for pruning soundness.

## 5. Non-Goals (Out of Scope)

❌ Implementing new k-hop algorithms beyond OAKN  
❌ Distributed k-hop queries across multiple nodes  
❌ GPU-accelerated k-hop processing  
❌ Advanced pruning beyond octree-based rejection  
❌ Visualization of k-hop neighborhoods  
❌ Full HNSW integration for vector operations  

## 6. Design Considerations

The OAKN implementation will use Octree spatial indexing for massive pruning:

**Algorithm**:
1. Use Octree to quickly identify octants that intersect with query sphere
2. Prune octants that are entirely outside query bounds using distance-to-box checks
3. Process only nodes in surviving octants during k-hop traversal
4. Maintain classic BFS semantics with spatial pruning optimization

**Implementation**:
- Use Octree to identify octants that intersect with query sphere
- Implement efficient distance-to-aabb checks for octant pruning
- Traverse only nodes in surviving octants during k-hop
- Maintain BFS level-by-level semantics with spatial constraint

**Optimizations**:
- SmallVec for small candidate sets to avoid heap allocations
- Rayon for parallel octant processing
- Cache-aligned structures using crossbeam::CachePadded
- Bounds-check elimination for performance-critical paths

## 7. Technical Considerations

- Memory allocation optimization with SmallVec for candidate sets
- Parallel processing with Rayon for octant traversal
- Integration with storage manager for node access
- MVCC snapshot integration for consistent reads
- Spatial pruning with Octree intersection tests
- Formal verification with Lean for pruning soundness
- Performance benchmarking with Criterion
- Allocation tracking with DHAT

## 8. Success Metrics

⚠️ **PENDING IMPLEMENTATION**:
- ❌ OAKN achieves 80-95% octant rejection for localized queries  
- ❌ k-hop traversal processes only relevant nodes within query sphere  
- ❌ Massive pruning achieved compared to classic k-hop approach  
- ❌ 50%+ reduction in heap allocations during k-hop operations  
- ❌ 2x+ speedup on multi-core systems with Rayon  
- ❌ Formal proof of pruning soundness in Lean  
- ❌ Integration with existing storage manager and MVCC  
- ❌ Performance superior to classic k-hop for spatially-constrained queries  
- ❌ Support for graphs with 1M+ nodes with spatial constraints  

## 9. Open Questions

- What is the optimal threshold for octant subdivision?
- How to efficiently implement octant-to-sphere intersection tests?
- What is the performance impact with Rayon parallelization?
- How to handle dynamic graphs with spatial reorganization?
- What cache line alignment strategies work best for spatial queries?
- How to optimize octant intersection tests for performance?