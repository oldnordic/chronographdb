# PRD: 4D Spacetime Upgrade - Complete System

## PRD ID: 0018

## Introduction/Overview

ChronographDB currently operates as a 3D-native graph database with spatial coordinates (x, y, z). This PRD defines the upgrade to a **4D spacetime system** where time becomes a first-class coordinate dimension alongside spatial dimensions. This architectural transformation enables:

- **Temporal queries**: Find "what existed at location (x,y,z) at time t?"
- **Historical traversal**: Navigate graph evolution across time
- **Causal reasoning**: Understand cause-effect relationships between events
- **Multiverse branching**: Maintain parallel timelines for simulation, testing, and development
- **Predictive analysis**: Interpolate/extrapolate missing states
- **What-if simulation**: Run counterfactual scenarios on forked timelines

The upgrade transforms ChronographDB from a spatial graph database into a **spacetime graph database** with full temporal reasoning capabilities, multiverse branch management, and AI-integrated causal inference.

## Goals

1. **Primary Goal**: Extend all core algorithms from 3D (x,y,z) to 4D (x,y,z,t) spacetime
2. **Temporal Indexing**: Implement 4D octree (ST-Octree) with Morton-4 encoding
3. **Historical Durability**: Build append-only Temporal Edge Buffer (TEB) for complete history
4. **MVCC Evolution**: Upgrade to Temporal-Causal MVCC (TC-MVCC) with branch awareness
5. **Multiverse Branching**: Enable snapshot/fork/merge operations for parallel timelines
6. **Causal Reasoning**: Generate and query causal relationships between events
7. **Temporal Inference**: Fill temporal gaps via interpolation/extrapolation
8. **Simulation Engine**: Support what-if scenarios and future state prediction
9. **AI Integration**: Provide hooks for coherence reasoning and path-linked deduction
10. **Backward Compatibility**: Maintain existing 3D query APIs with t=now defaults

## User Stories

### Story 1: Historical Spatial Query
**As a** data analyst
**I want to** query "what nodes existed at coordinates (10, 20, 30) at timestamp 1640000000"
**So that** I can reconstruct historical states of the spatial graph

### Story 2: Temporal Pathfinding
**As a** logistics planner
**I want to** find the optimal path from A to B considering both spatial distance and time constraints
**So that** I can route deliveries accounting for traffic patterns at different times

### Story 3: Causal Analysis
**As a** system operator
**I want to** trace "why did node N reach state S at time T?"
**So that** I can perform root cause analysis on system anomalies

### Story 4: Timeline Branching
**As a** simulation engineer
**I want to** fork a timeline at t=T, apply changes, and compare outcomes
**So that** I can test what-if scenarios without affecting production data

### Story 5: Historical Traversal
**As a** auditor
**I want to** traverse the graph as it existed during a specific time window [t1, t2]
**So that** I can verify system behavior during compliance periods

### Story 6: Temporal Interpolation
**As a** robotics engineer
**I want to** predict node positions at times between recorded samples
**So that** I can fill gaps in sensor data for smooth motion planning

## Functional Requirements

### FR-1: Data Model (Spacetime Nodes & Edges)

#### FR-1.1: Spacetime Node Structure
- Each node MUST have 4D pose: `{x: f64, y: f64, z: f64, t: i64}`
- Time `t` MUST be stored in nanoseconds (Unix epoch ns or logical clock)
- Nodes MUST support arbitrary JSON attributes payload
- Nodes MUST include metadata: `{branch: BranchId, ver: u64}`

#### FR-1.2: Spacetime Edge Types
- Edges MUST support source and destination at specific times: `src@t1 → dst@t2`
- Edges MUST support four kinds: `Spatial`, `Semantic`, `Causal`, `Evolution`
- `Evolution` edges MUST connect the same entity across time
- Edges MUST include weight/cost field for pathfinding

#### FR-1.3: Branch-Aware Versioning
- All mutations MUST be tagged with `{branch_id, version, epoch}`
- System MUST maintain immutable parent lineage for branches

### FR-2: 4D Spatial-Temporal Indexing

#### FR-2.1: ST-Octree Implementation
- MUST implement 4D octree subdividing (x,y,z,t) space recursively
- MUST use morton4 (4D Z-order curve) keys for cache-friendly traversal
- Leaf capacity MUST be configurable (default 256 nodes)
- Max depth MUST be configurable (default 28 levels)

#### FR-2.2: Temporal LSM
- MUST implement append-only Temporal Edge Buffer (TEB)
- TEB records MUST be immutable once written
- MUST support efficient range queries on time dimension

#### FR-2.3: Branch Registry
- MUST maintain registry of all branches with parent relationships
- MUST store snapshot metadata for point-in-time recovery

### FR-3: Spacetime Algorithms

#### FR-3.1: G4-A* (Spacetime A*)
- MUST extend G3-A* to 4D with cost function:
  - `f(n) = g(n) + h(n)`
  - `g(n) = α*spatial + β*temporal + γ*semantic + δ*risk`
  - `h(n) = α*||Δx,Δy,Δz||₂ + β*|Δt|/τ`
- MUST support tunable weights: α, β, γ, δ ≥ 0
- MUST use OAKN-4 for neighbor pruning via ST-Octree

#### FR-3.2: HBFS (Historical BFS)
- MUST perform BFS constrained to time window [t_min, t_max]
- MUST support max depth parameter
- MUST track parent pointers and distance from source

#### FR-3.3: OAKN-4 (4D k-Hop Acceleration)
- MUST extend OAKN to query ST-Octree with: `(center_xyz, radius_xyz, center_t, radius_t)`
- MUST prune ≥80% of candidates before graph traversal (performance requirement)
- MUST support k-hop neighborhood queries

#### FR-3.4: Upgrade Existing 3D Algorithms
- VFBFS: MUST add optional time window parameter (default: t=now)
- D3-kNN: MUST support temporal decay: `exp(-|Δt|/λ)`
- SSRS-3D → SSRS-4D: MUST ensure temporal diversity in representative set

### FR-4: Temporal Edge Buffer (TEB)

#### FR-4.1: Append-Only Log
- MUST record all mutations as immutable TEB records
- Record format: `{ts_ns, branch, op, key, payload}`
- Operations: `InsertNode`, `UpdateNode`, `DeleteNode`, `InsertEdge`, `UpdateEdge`, `DeleteEdge`

#### FR-4.2: Replay Capability
- MUST support `replay(branch, t0..t1)` to reconstruct any historical state
- MUST support `materialize(branch, t)` for fast checkpoint creation

#### FR-4.3: Durability
- MUST fsync via WAL group commits for durability
- MUST support configurable flush intervals

### FR-5: Temporal-Causal MVCC (TC-MVCC)

#### FR-5.1: Versioning Scheme
- Version tuple: `(epoch, branch, verno)`
- Visibility rule: version visible if `epoch ≤ read_epoch ∧ branch ∈ ancestry(read_branch)`

#### FR-5.2: Causality Tracking
- MUST support optional vector clocks for causal consistency
- MUST enforce: `vc ⊑ read_vc` for causally consistent reads

#### FR-5.3: Transaction API
- `BEGIN AT t, branch=B, mode={read|write}`
- `COMMIT` → allocate epoch and publish
- `FORK from (t, B)` → create new BranchId
- `MERGE B2→B1 with resolver` (CRDT/last-writer/semantic)

### FR-6: Multiverse Branch Registry (MBR)

#### FR-6.1: Branch Operations
- `snapshot(name, at_t, branch_B)` → create named snapshot
- `fork(from_snapshot, new_branch)` → create new timeline
- `promote(branch_src→dst, window, policy)` → merge changes back
- `lineage(branch)` → return DAG of branch ancestry

#### FR-6.2: Storage Efficiency
- MUST use TEB segment references for space-efficient snapshots
- MUST store only delta between snapshots

#### FR-6.3: Metadata Management
- MUST maintain: `{BranchId, parent, created_at, tip_epoch}`

### FR-7: Causal Arrow Generator (CAG-1)

#### FR-7.1: Event Processing
- MUST accept event stream: `(actor, action, target, ts, context)`
- MUST support configurable causal rules: `if predicate(ei, ej) then cause(i→j)`

#### FR-7.2: Edge Generation
- MUST create `Causal` edges when: `ei.ts < ej.ts ∧ compatible(ei,ej) ∧ within_window(Δt)`
- MUST assign causal score/weight based on domain rules

#### FR-7.3: DAG Enforcement
- MUST detect and reject cycles in causal graph
- MUST maintain acyclicity invariant

### FR-8: Temporal Inference Stitching (TIS)

#### FR-8.1: Interpolation Methods
- MUST support linear/affine interpolation for pose
- MUST support Kalman/UKF for noisy motion
- SHOULD support Gaussian Process (GP) with RBF kernel

#### FR-8.2: Inference API
- `predict(node_id, t_query, method, constraints)` → inferred state
- MUST enforce constraints: walls, speed caps, forbidden regions

#### FR-8.3: Error Bounds
- MUST track and report interpolation error/confidence

### FR-9: Delta Simulation Engine (Δ-SIM)

#### FR-9.1: Simulation Workflow
- Fork branch: `b_sim = fork(from {t0, B})`
- Apply Δ events (proposed changes)
- Evolve with dynamics (rules, learned models)
- Inspect outcomes with G4-A, HBFS, CAG-1

#### FR-9.2: Isolation
- MUST ensure no writes leak to source branch unless promoted
- MUST support rollback/discard of simulation branch

#### FR-9.3: Simulation API
- `simulate({from:{t0,B}, deltas, horizon, ruleset})` → Report with outcomes

### FR-10: AI Integration Hooks

#### FR-10.1: CRNX-Graph (Coherence Reasoning Network)
- MUST store AI reasoning steps as graph nodes/edges
- MUST tag with origin: `{prompt_id, model, seed}`

#### FR-10.2: PLD (Path-Linked Deduction)
- `record_reasoning(path, labels, score)` → create semantic edge chain
- `replay(path_id)` → stream reasoning steps for audit/explain

#### FR-10.3: DWX-1 (Dynamic Weight Exchange)
- MUST feed SSRS-4D summaries into AI context window
- SHOULD persist learned patterns as Semantic edges

### FR-11: Query API

#### FR-11.1: Spacetime Range Search
- `GET /st/box?x=..&y=..&z=..&t_min=..&t_max=..` → nodes in 4D box

#### FR-11.2: Spacetime Pathfinding
- `POST /st/path {start, goal, alpha, beta, gamma, delta, radius, dt}` → path

#### FR-11.3: Historical Traversal
- `GET /st/hbfs?src=ID&t_min=..&t_max=..&depth=..` → BFS result

#### FR-11.4: Causal Explain
- `GET /st/why?event=ID&window=..` → causal chain

#### FR-11.5: Branch Management
- `POST /st/snapshot {...}` → create snapshot
- `POST /st/fork {...}` → fork timeline
- `POST /st/promote {...}` → merge branch

## Non-Goals (Out of Scope)

1. **NOT implementing distributed consensus** - Single-node only for Phase 1
2. **NOT implementing cross-datacenter replication** - Future consideration
3. **NOT implementing real-time streaming updates** - Batch processing only
4. **NOT implementing full SQL compatibility** - Custom query API only
5. **NOT implementing GUI/visualization tools** - API-only interface
6. **NOT backward incompatible changes** - Existing 3D APIs must continue working

## Technical Considerations

### Architecture
- Extends existing storage layer with temporal dimension
- Uses memory-mapped files for ST-Octree (same as current 3D Octree)
- TEB implemented as append-only log (similar to WAL)
- TC-MVCC builds on existing epoch-based MVCC

### Dependencies
- Existing storage layer (NodeStore, EdgeStore)
- Existing concurrency primitives (EpochManager, DeltaBuffer)
- Existing spatial indexing (Octree → ST-Octree)
- Morton encoding library (extend to 4D)

### Performance Targets
- ST-Octree pruning: ≥80% candidate reduction
- G4-A* overhead: <30% vs G3-A* for β=0 (time-free case)
- TEB append: <100μs per record
- Materialize snapshot: <2s for 1M nodes
- Fork/promote: <500ms for typical branch

### Safety & Verification
- Kani proofs for morton4 encoding
- LinCheck for TC-MVCC concurrent operations
- Property testing for TEB replay determinism
- Cycle detection in CAG-1 causal graphs

## Design Considerations

### 4D Morton Encoding
- Interleave 4 dimensions (x,y,z,t) vs current 3D
- Use i128 for morton codes to support higher resolution
- Maintain cache-friendly Z-order properties

### Time Representation
- Use i64 for nanosecond precision (±292 years from epoch)
- Support both Unix timestamp and logical clocks
- Normalize time units in cost functions via τ parameter

### Branch Storage
- Copy-on-write for branch forks
- Store only deltas in TEB
- Reference counting for shared segments

## Success Metrics

### Functional Metrics
- ✅ All 16 functional requirement categories implemented
- ✅ 100% test pass rate (unit + integration)
- ✅ Zero quality standard violations
- ✅ API documentation complete

### Performance Metrics
- ✅ ST-Octree achieves ≥80% pruning on uniform 4D data
- ✅ G4-A* completes within 2x time of G3-A* for equivalent spatial problem
- ✅ TEB append throughput ≥10K ops/sec
- ✅ Snapshot materialization <2s for 1M nodes
- ✅ Fork operation <500ms

### Quality Metrics
- ✅ Kani proofs pass for morton4 and critical paths
- ✅ LinCheck verifies TC-MVCC concurrency safety
- ✅ Property tests validate TEB replay determinism
- ✅ Cycle detection in CAG-1 catches all test cases

## Implementation Phases

### Phase A: Infrastructure (Weeks 1-2)
- TEB append-only log
- ST-Octree with morton4 encoding
- TC-MVCC snapshot isolation
- **Dependencies**: None (foundation)

### Phase B: Queries (Weeks 3-4)
- G4-A* spacetime pathfinding
- HBFS historical traversal
- OAKN-4 4D k-hop queries
- **Dependencies**: Phase A complete

### Phase C: Causality (Weeks 5-6)
- CAG-1 causal edge generation
- Explain-why API
- Causal DAG validation
- **Dependencies**: Phase B complete

### Phase D: Branches (Weeks 7-8)
- MBR snapshot/fork/promote
- Branch lineage tracking
- Cross-branch queries
- **Dependencies**: Phase C complete

### Phase E: Reasoning (Weeks 9-10)
- CRNX/PLD reasoning hooks
- SSRS-4D with temporal diversity
- DWX-1 AI integration
- **Dependencies**: Phase D complete

### Phase F: Simulation (Weeks 11-12)
- TIS temporal interpolation
- Δ-SIM simulation engine
- What-if scenario API
- **Dependencies**: Phase E complete

## Open Questions

1. **Time Resolution**: Is nanosecond precision sufficient, or do we need picoseconds for some domains?
2. **Branch Limits**: What is the maximum number of concurrent branches we need to support?
3. **Causal Rule DSL**: Should CAG-1 rules use a custom DSL or embedded Rust closures?
4. **AI Model Integration**: Which specific AI models should DWX-1 initially support?
5. **Simulation Horizon**: What is the typical time horizon for Δ-SIM simulations?
6. **Backward Compatibility**: How do we handle migration of existing 3D-only data to 4D?

## Configuration Example

```json
{
  "engine": {
    "time_unit": "ns",
    "branch_default": "main",
    "st_octree": {
      "leaf_cap": 256,
      "max_depth": 28
    }
  },
  "mvcc": {
    "mode": "temporal-causal",
    "vector_clock": true
  },
  "paths": {
    "alpha": 1.0,
    "beta": 0.25,
    "tau": 1.0e9,
    "radius_xyz": 5.0,
    "radius_t": 2.0e9
  },
  "mbr": {
    "materialize_interval_ns": 5.0e9
  },
  "teb": {
    "flush_interval_ms": 100,
    "segment_size_mb": 64
  }
}
```

## References

- Current 3D architecture: `docs/ADR-001-3D-Native-Graph-Engine.md`
- G3-A* algorithm: `docs/02-Algorithms.md`
- MVCC implementation: `src/concurrency/`
- Storage layer: `docs/03-Storage-Engine-Architecture.md`

---

**Document Status**: Draft
**Created**: 2025-11-06
**Author**: ChronographDB Team
**Next Steps**: Phase-specific PRDs and task breakdowns
