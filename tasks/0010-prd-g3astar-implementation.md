# GeoGraphDB — G3-A* Implementation PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system currently lacks the Geometric-Graph A* algorithm (G3-A*) described in the architecture document. This PRD outlines the implementation of G3-A* to find optimal paths that balance semantic edge weights with geometric distance. The algorithm uses a heuristic that combines semantic cost (edge weight) with geometric distance (3D spatial proximity) to achieve superior pathfinding performance compared to classic A*.

Based on research findings, this implementation will incorporate multi-objective cost functions, allocation optimization, and formal verification strategies.

## 2. Goals

✅ Document G3-A* algorithm requirements with multi-objective cost function  
⚠️ **PENDING**: Implement G3-A* algorithm for multi-objective pathfinding  
⚠️ **PENDING**: Balance semantic edge weights with geometric distance in cost function  
⚠️ **PENDING**: Provide optimal pathfinding with admissible heuristic (h(x) ≤ actual_cost)  
⚠️ **PENDING**: Optimize for memory allocation with SmallVec and pre-allocated pools  
⚠️ **PENDING**: Enable parallel processing with Rayon for large-scale pathfinding  
⚠️ **PENDING**: Include formal verification strategies (Lean, Kani, Dafny)  
⚠️ **PENDING**: Integrate with existing storage manager and MVCC  

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB system, I need a heuristic that combines semantic and geometric cost so G3-A* finds truly optimal paths. |
| As a GeoGraphDB algorithm, I need an admissible heuristic so path quality is guaranteed optimal. |
| As a GeoGraphDB user, I need multi-objective pathfinding so my routes consider both semantics and geometry. |
| As a GeoGraphDB developer, I need allocation optimization so memory pressure remains low during pathfinding. |
| As a GeoGraphDB system, I need parallel processing so G3-A* scales to multi-core systems. |
| As a GeoGraphDB maintainer, I need formal verification so heuristic admissibility is mathematically proven. |

## 4. Functional Requirements

1. The system must implement the G3-A* algorithm for multi-objective pathfinding.
2. The system must combine semantic edge weights with geometric distance in the cost function.
3. The system must provide an admissible heuristic that guarantees optimal paths.
4. The system must optimize memory allocation using SmallVec for open/close sets.
5. The system must enable parallel processing using Rayon for path exploration.
6. The system must integrate with existing storage manager for node access.
7. The system must work with MVCC snapshots for consistent reads.
8. The system must support formal verification with Lean proofs for heuristic admissibility.

## 5. Non-Goals (Out of Scope)

❌ Implementing new pathfinding algorithms beyond G3-A*  
❌ Distributed pathfinding across multiple nodes  
❌ GPU-accelerated pathfinding  
❌ Advanced heuristics beyond geometric admissibility  
❌ Visualization of pathfinding results  

## 6. Design Considerations

The G3-A* implementation will use a multi-objective cost function:

**Cost Function**:
For an edge `e=(u,v)`, the cost is a weighted sum:
`C(e) = λ₁ * w_edge(e) + λ₂ * ||p(u) - p(v)||² + λ₃ * φ_chunk(e)`

Where:
- `w_edge(e)`: Semantic weight of the edge
- `||p(u) - p(v)||²`: Squared Euclidean distance between nodes
- `φ_chunk(e)`: Penalty or cost associated with traversing a specific chunk/voxel
- `λ₁, λ₂, λ₃`: Weights for each component

**Heuristic**:
The A* heuristic `h(x)` is the Euclidean distance to the target, scaled by α ≤ 1:
`h(x) = α * ||p(x) - p(t)||²`

Where α ensures admissibility when combined with semantic weights.

**Algorithm**:
1. Use priority queue (from priority-queue crate) with composite cost function
2. Expand nodes based on combined semantic/geometric cost
3. Apply admissible heuristic for optimal pathfinding
4. Track g-cost (actual cost from start) and f-cost (g + h)

**Optimizations**:
- SmallVec for small priority queue entries to avoid heap allocations
- Rayon for parallel path exploration
- Cache-aligned structures using crossbeam::CachePadded
- Bounds-check elimination for performance-critical paths

## 7. Technical Considerations

- Memory allocation optimization with SmallVec for priority queue entries
- Parallel processing with Rayon for path exploration
- Integration with storage manager for node access
- MVCC snapshot integration for consistent reads
- Multi-objective cost function balancing semantics and geometry
- Formal verification with Lean for heuristic admissibility
- Performance benchmarking with Criterion
- Allocation tracking with DHAT

## 8. Success Metrics

⚠️ **PENDING IMPLEMENTATION**:
- ❌ G3-A* provides optimal paths with proven admissible heuristic  
- ❌ Cost function balances semantic weights and geometric distance effectively  
- ❌ 50%+ reduction in heap allocations during pathfinding  
- ❌ 2x+ speedup on multi-core systems with Rayon  
- ❌ Formal proof of heuristic admissibility in Lean  
- ❌ Integration with existing storage manager and MVCC  
- ❌ Performance comparable to or better than classic A*  
- ❌ Support for graphs with 1M+ nodes for pathfinding  

## 9. Open Questions

- What are the optimal weights for semantic vs geometric cost?
- How to efficiently calculate chunk penalties in φ_chunk(e)?
- What is the performance impact with Rayon parallelization?
- How to handle dynamic graphs with changing edge weights?
- What cache line alignment strategies work best for pathfinding?
- How to optimize heuristic calculation for performance-critical paths?