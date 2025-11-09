# PRD: Phase B - Spacetime Queries

## PRD ID: 0020
## Parent PRD: 0018 (4D Spacetime Upgrade)
## Phase: B (Queries)
## Timeline: Weeks 3-4
## Dependencies: Phase A (0019) Complete

## Introduction/Overview

Phase B implements the core query algorithms for 4D spacetime operations. Building on Phase A's infrastructure (TEB, ST-Octree, TC-MVCC), this phase delivers algorithms that navigate and search the spacetime graph:

- **G4-A***: Spacetime A* pathfinding with tunable spatial/temporal costs
- **HBFS**: Historical BFS constrained to time windows
- **OAKN-4**: 4D octree-accelerated k-hop neighborhood queries
- **Upgraded 3D Algorithms**: VFBFS, D3-kNN, SSRS-3D extended to 4D

These algorithms enable applications to query both spatial and temporal dimensions efficiently.

## Goals

1. Implement G4-A* for optimal spacetime pathfinding
2. Implement HBFS for historical graph traversal
3. Extend OAKN to 4D (OAKN-4) for efficient neighbor pruning
4. Upgrade existing 3D algorithms to support temporal dimension
5. Achieve performance targets: <30% overhead vs 3D algorithms when β=0

## User Stories

### Story 1: Time-Aware Pathfinding
**As a** route planner
**I want** to find the shortest path considering both spatial distance and temporal constraints
**So that** I can optimize for arrival time, not just distance

### Story 2: Historical Exploration
**As a** historian
**I want** to traverse the graph as it existed between [t1, t2]
**So that** I can analyze network evolution over time

### Story 3: Spatiotemporal Neighborhood
**As a** proximity analyst
**I want** to find nodes within spatial radius R and temporal window ±Δt
**So that** I can identify relevant entities in both space and time

### Story 4: Temporal Decay in k-NN
**As a** recommendation engine developer
**I want** k-NN queries to favor temporally recent nodes
**So that** recommendations reflect current rather than historical preferences

## Functional Requirements

### FR-B1: G4-A* (Spacetime A*)

#### FR-B1.1: Cost Function
```rust
struct G4Params {
    alpha: f64,      // Spatial cost weight
    beta: f64,       // Temporal cost weight
    gamma: f64,      // Semantic cost weight
    delta: f64,      // Risk cost weight
    tau: f64,        // Time scaling constant (converts time to spatial units)
    radius_xyz: f64, // Spatial pruning radius
    radius_t: i64,   // Temporal pruning window (ns)
}

fn cost_g(edge: &Edge, params: &G4Params) -> f64 {
    params.alpha * spatial_cost(edge)
    + params.beta * temporal_cost(edge)
    + params.gamma * semantic_cost(edge)
    + params.delta * risk_cost(edge)
}

fn heuristic(node: NodeId, goal: NodeId, params: &G4Params) -> f64 {
    let spatial_dist = euclidean_3d(node.xyz(), goal.xyz());
    let temporal_dist = (node.t() - goal.t()).abs() as f64 / params.tau;
    params.alpha * spatial_dist + params.beta * temporal_dist
}
```

#### FR-B1.2: Algorithm Implementation
```rust
fn g4_astar(
    start: NodeId,
    goal: NodeId,
    params: G4Params,
    st_octree: &STOctree,
    edge_store: &EdgeStore,
) -> Result<Vec<NodeId>>
```
- MUST use priority queue (MinHeap) ordered by f(n) = g(n) + h(n)
- MUST track `came_from` map for path reconstruction
- MUST use OAKN-4 to prune neighbors via ST-Octree window
- MUST terminate when goal reached or open set empty
- MUST return NO_PATH if unreachable

#### FR-B1.3: Neighbor Expansion
- MUST query ST-Octree for candidates within: `(node.xyz ± radius_xyz, node.t ± radius_t)`
- MUST filter candidates to actual graph neighbors
- MUST support early termination if goal found

#### FR-B1.4: Performance
- MUST complete within 2x time of G3-A* for equivalent spatial problem (β=0)
- MUST achieve O(E log V) complexity with OAKN-4 pruning

### FR-B2: HBFS (Historical BFS)

#### FR-B2.1: Algorithm Signature
```rust
fn hbfs(
    src: NodeId,
    t_min: i64,
    t_max: i64,
    max_depth: usize,
    edge_store: &EdgeStore,
) -> Result<HBFSResult>

struct HBFSResult {
    parent: HashMap<NodeId, NodeId>,
    distance: HashMap<NodeId, usize>,
    visited: HashSet<NodeId>,
}
```

#### FR-B2.2: Traversal Rules
- MUST perform layer-by-layer BFS
- MUST only follow edges with: `edge.t ∈ [t_min, t_max]`
- MUST respect max_depth limit
- MUST track parent pointers for path reconstruction
- MUST track distance from source

#### FR-B2.3: Time Window Handling
- MUST query edge store for edges in time range efficiently
- MUST handle cases where no edges exist in [t_min, t_max]
- MUST return empty result if source not in time window

#### FR-B2.4: Use Cases
- "What existed here then?" queries
- Lineage walks through entity evolution
- Audit trails for compliance

### FR-B3: OAKN-4 (4D k-Hop Acceleration)

#### FR-B3.1: Query Interface
```rust
fn oakn4(
    center: NodeId,
    radius_xyz: f64,
    radius_t: i64,
    k: usize,
    st_octree: &STOctree,
    edge_store: &EdgeStore,
) -> Result<Vec<NodeId>>
```

#### FR-B3.2: Implementation Strategy
- MUST query ST-Octree for spatial-temporal candidates:
  - Spatial sphere: `(center.xyz, radius_xyz)`
  - Temporal window: `[center.t - radius_t, center.t + radius_t]`
- MUST perform k-hop BFS on filtered candidate set
- MUST prune ≥80% of nodes via ST-Octree (performance requirement)

#### FR-B3.3: Optimization
- MUST avoid expanding nodes outside ST-Octree bounds
- MUST terminate early if k hops completed
- MUST use visited set to avoid cycles

### FR-B4: Upgrade Existing 3D Algorithms

#### FR-B4.1: VFBFS → VFBFS-4D
```rust
struct VFBFSParams {
    t_min: Option<i64>,  // Optional time window
    t_max: Option<i64>,
    voxel_size: f64,
    // ... existing params
}
```
- MUST add optional `t_min`, `t_max` parameters
- DEFAULT: `t_min=t_max=now` for current-state scans
- MUST group frontier by both spatial voxels and temporal slices
- MUST maintain BFS level guarantees

#### FR-B4.2: D3-kNN → D4-kNN
```rust
fn d4_knn(
    query: NodeId,
    k: usize,
    candidates: &[NodeRec],
    lambda: f64,  // Temporal decay parameter
) -> Result<Vec<NodeId>>
```
- MUST add temporal decay term to distance calculation:
  ```rust
  fn score(node: &NodeRec, query: &NodeRec, lambda: f64) -> f64 {
      let spatial_dist = euclidean_3d(node.xyz(), query.xyz());
      let temporal_dist = (node.t - query.t).abs() as f64;
      let temporal_decay = (-temporal_dist / lambda).exp();
      spatial_dist * temporal_decay
  }
  ```
- MUST maintain k-heap for top-k tracking
- MUST use ST-Octree for candidate generation

#### FR-B4.3: SSRS-3D → SSRS-4D
```rust
fn ssrs_4d(
    nodes: &[NodeRec],
    k: usize,
    params: SSRS4DParams,
) -> Result<Vec<NodeId>>

struct SSRS4DParams {
    spatial_weight: f64,
    temporal_weight: f64,
    submodular_fn: Box<dyn Fn(&[NodeId]) -> f64>,
}
```
- MUST ensure temporal diversity in representative set
- MUST balance spatial spread and temporal coverage
- MUST maintain greedy submodular selection
- MUST preserve (1 - 1/e) approximation guarantee

## Non-Functional Requirements

### Performance
- G4-A*: <30% overhead vs G3-A* when β=0
- HBFS: comparable to standard BFS when [t_min, t_max] covers all edges
- OAKN-4: ≥80% pruning ratio on typical workloads
- D4-kNN: <50% overhead vs D3-kNN

### Scalability
- G4-A*: handle graphs with 10M nodes, 100M edges
- HBFS: support time windows spanning months of history
- OAKN-4: work efficiently with ST-Octrees containing 10M points

### Correctness
- G4-A*: return optimal path or NO_PATH (admissible heuristic)
- HBFS: visit all reachable nodes within time window
- OAKN-4: zero false negatives (may have false positives, filtered by BFS)
- Temporal decay: monotonically decreasing with |Δt|

## Acceptance Criteria

- [ ] G4-A* finds optimal spacetime paths (verified vs ground truth)
- [ ] G4-A* reduces to G3-A* when β=0 (backward compatibility test)
- [ ] HBFS returns strict subset of BFS with time filtering
- [ ] HBFS correctly handles empty time windows
- [ ] OAKN-4 achieves ≥80% pruning on uniform 4D data
- [ ] OAKN-4 returns same results as exhaustive k-hop BFS
- [ ] VFBFS-4D maintains cache locality with temporal grouping
- [ ] D4-kNN with λ→∞ reduces to D3-kNN (no temporal decay)
- [ ] SSRS-4D produces temporally diverse representative sets
- [ ] All algorithms handle edge cases (empty graphs, unreachable goals, etc.)
- [ ] Performance benchmarks meet targets
- [ ] Zero quality standard violations

## Technical Considerations

### G4-A* Heuristic Admissibility
- Euclidean distance is admissible for spatial component
- Linear time difference is admissible for temporal component
- Must ensure h(n) ≤ actual cost to maintain optimality

### HBFS Edge Filtering
- Use TEB time index for efficient edge lookup
- Consider caching frequently queried time ranges
- Handle overlapping time windows efficiently

### OAKN-4 Pruning Strategy
- Balance ST-Octree query cost vs BFS cost
- Tune radius parameters based on graph density
- Consider adaptive radius expansion if initial query returns too few candidates

### Temporal Decay Function
- Exponential decay: `exp(-|Δt|/λ)` is standard choice
- Alternative: inverse distance `1 / (1 + |Δt|/λ)`
- Make decay function pluggable for domain-specific needs

## Success Metrics

### Functional
- ✅ All FR-B1 through FR-B4 implemented
- ✅ 100% test pass rate
- ✅ API documentation complete
- ✅ Integration tests with Phase A infrastructure

### Performance
- ✅ G4-A*: <30% overhead vs G3-A* (β=0)
- ✅ OAKN-4: ≥80% pruning ratio
- ✅ HBFS: <2x standard BFS for windowed queries
- ✅ D4-kNN: <50% overhead vs D3-kNN

### Quality
- ✅ Property tests verify algorithm correctness
- ✅ Benchmark suite establishes performance baselines
- ✅ Edge cases handled gracefully
- ✅ Error messages are clear and actionable

## Dependencies

- Phase A (0019): TEB, ST-Octree, TC-MVCC
- Existing G3-A* implementation: `src/lib.rs`
- Existing VFBFS, OAKN, D3-kNN: `src/lib.rs`
- Existing SSRS-3D: `src/lib.rs`

## Open Questions

1. Should G4-A* support multiple goals (any of N destinations)?
2. What is the default value for temporal decay parameter λ?
3. Should HBFS support bidirectional search for long time windows?
4. How to handle nodes that move in space over time (Evolution edges)?
5. Should SSRS-4D use different submodular functions for spatial vs temporal diversity?

## Testing Strategy

### Unit Tests
- G4-A* path optimality on known graphs
- HBFS correctness with various time windows
- OAKN-4 pruning effectiveness
- Temporal decay function properties

### Property Tests
- G4-A* heuristic admissibility
- HBFS subset relationship to full BFS
- OAKN-4 zero false negatives
- SSRS-4D temporal diversity

### Integration Tests
- End-to-end: insert spacetime graph → query with G4-A*
- Backward compatibility: verify 3D algorithms with t=now
- Cross-phase: use TEB for historical queries

### Benchmarks
- G4-A* vs G3-A* (various α, β values)
- HBFS on real-world temporal graphs
- OAKN-4 pruning ratio vs exhaustive BFS
- D4-kNN latency distribution

---

**Document Status**: Draft
**Created**: 2025-11-06
**Depends On**: PRD-0019
**Next Phase**: Phase C (Causality)
