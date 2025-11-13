# Future Features: Best-of-Breed Integration

**Status**: Future Enhancement Plan
**Created**: 2025-11-13
**Goal**: Bolt on the best features from PostgreSQL, FAISS/Qdrant, and Neo4j while keeping GeoGraphDB's 3D-native core

---

## Philosophy

Keep GeoGraphDB's 3D-native core and **bolt on** "the best of" Postgres, FAISS/Qdrant, and Neo4j as **complementary modules, not replacements**.

**Key Principle**: Additive enhancement, not replacement. The 3D-spatial-temporal foundation remains primary.

---

## What to Borrow (and Why)

### From PostgreSQL

**MVCC & Concurrency:**
- MVCC with snapshot isolation + tuple visibility map
- Higher write/read concurrency
- Zero reader-writer blocking (already partially implemented)

**Durability & Recovery:**
- WAL + ARIES-style crash recovery (already partially implemented)
- Checkpoints with hot-standby replay
- Point-in-Time Recovery (PITR)

**Index Families:**
- B-tree for exact/range queries
- GiST/GiN-like hooks for custom indexes
- BRIN-like segment summaries for cold data

**Query Planner:**
- Cost-based joins/filters
- Statistics collection
- Multi-index query plans
- Adaptive query optimization

**Foreign Data Wrappers (FDW):**
- Expose external tables
- Bridge to Neo4j/Qdrant when needed
- Transparent data federation

---

### From FAISS/Qdrant

**ANN Backends:**
- HNSW (best hybrid filtering)
- IVF-Flat (fast approximate search)
- IVF-PQ/OPQ (memory-efficient)
- On-GPU optional acceleration

**Hybrid Filtering:**
- Scalar + vector filtering
- Payload filters before/after ANN probe
- Efficient pre-filtering strategies

**Operational Features:**
- Collection/shard/replication semantics
- Background compaction & snapshotting
- Online index rebuilds

**Compression:**
- Product quantization (PQ)
- Residual quantization
- Shrink RAM/GPU footprint (8-64x compression)

---

### From Neo4j

**Property Graph Layer:**
- Labels, properties, relationships on top of 3D nodes/edges
- Native property graph storage (CSR adjacency)
- Efficient label indexing

**Pattern Matching:**
- Cypher/GQL subset → planner IR
- Variable-length traversals
- Path finding primitives

**Graph Algorithms:**
- Built-ins/APOC-style procedures
- Server plugins for custom procedures
- Graph algorithm library:
  - Shortest path (leverage existing G3-A*)
  - k-hop neighbors (leverage existing OAKN)
  - Community detection (Louvain, Label Propagation)
  - Centrality metrics (PageRank, Betweenness)

---

## Keep GeoGraphDB Special (Non-Negotiables)

### Core Identity

1. **3D-First Storage**
   - Octree acceleration stays primary
   - Spatial layout is co-equal with graph connectivity
   - Morton encoding for cache locality

2. **Geometric Algorithms (Native Paths)**
   - G3-A* (geometric-graph pathfinding)
   - VFBFS (voxel-frontier BFS)
   - OAKN (octree-accelerated k-hop)
   - D3-kNN (spatial-aware k-nearest neighbor)
   - SSRS-3D (spatial-submodular representative sets)

3. **Time as 4th Dimension**
   - Snapshot/timeboxed queries
   - Temporal pruning in planner
   - MVCC timestamps for time-travel queries

4. **GPU/SIMD Acceleration**
   - Geometric kernels stay the fast lane
   - ANN/graph are **additive lanes**, not replacements
   - Native CPU SIMD fallback always available

---

## Architecture Sketch

### 1. Core Engine (Unchanged Fundamentals)

```
┌─────────────────────────────────────┐
│   3D-Native Storage (Primary)       │
│   - Columnar + page store           │
│   - Octree index (first-class)      │
│   - MVCC visibility + epoch GC      │
│   - Morton encoding                 │
└─────────────────────────────────────┘
         ↓
    (Enhanced with)
         ↓
┌─────────────────────────────────────┐
│   Pluggable Extensions              │
│   - Vector indexes (HNSW, IVF, PQ)  │
│   - Property graph layer            │
│   - B-tree/GiST indexes             │
│   - Foreign data wrappers           │
└─────────────────────────────────────┘
```

### 2. Pluggable Index Fabric

```rust
pub enum IndexKind {
    Octree,        // Native 3D spatial
    BTree,         // Exact/range queries
    GiST,          // Generalized search tree
    HNSW,          // Vector ANN
    IVF,           // Inverted file index
    PQ,            // Product quantization
    BRINlike,      // Block range index
}

pub trait Index: Send + Sync {
    fn build(&mut self) -> Result<()>;
    fn insert(&mut self, key: &[u8], value: &[u8]) -> Result<()>;
    fn delete(&mut self, key: &[u8]) -> Result<()>;
    fn probe(&self, predicate: &Predicate) -> Result<Vec<RowId>>;
    fn probe_vector(&self, vec: &[f32], k: usize) -> Result<Vec<(RowId, f32)>>;
    fn cost(&self, stats: &Statistics) -> CostEstimate;
}
```

**Implementations:**
- Each index type behind common trait
- Vector backends can live CPU or ROCm/Vulkan GPU
- Indexes cooperate in query plans (see Planner section)

### 3. Unified WAL/Recovery

**Logical Record Types:**
- Page operations (node/edge storage)
- Index operations (octree, B-tree, HNSW)
- ANN graph mutations
- Property graph changes
- PQ codebook updates

**Write-Ahead Protocol:**
1. Write WAL record
2. Group commit (batch fsync)
3. Apply to in-memory structures
4. Background checkpoint

**Checkpoints Capture:**
- Octree roots + internal nodes
- ANN graph topology (HNSW layers)
- PQ codebooks + centroids
- B-tree/GiST index pages
- Property graph CSR structure

**Recovery:**
- Replay WAL from last checkpoint
- Reconstruct all index structures
- Validate MVCC consistency
- Resume background tasks

### 4. Query Planner & IR

**Logical Plan Supports:**
- Filters (scalar predicates)
- Pattern matches (graph traversals)
- Vector probes (ANN search)
- Spatial operations (octree queries)
- Time windows (MVCC snapshots)

**Cost Model Merges:**
```rust
pub struct CostEstimate {
    spatial_cost: f64,      // Octree selectivity
    ann_probe_cost: f64,    // ef, M, nprobe parameters
    pq_recall_penalty: f64, // Compression trade-off
    traversal_cost: f64,    // Graph expansion cost
    io_cost: f64,           // Page fetches
    cpu_cost: f64,          // Computation
}
```

**Hybrid Plans:**
Example: `WHERE within_sphere(...) AND label='poi' AND ANN(vector) k=100`

```
Plan:
1. Octree probe → candidate set C1 (spatial filter)
2. Label index scan → C2 (graph filter)
3. Intersect C1 ∩ C2 → C3 (pushdown)
4. ANN probe on C3 → top-K (vector filter)
5. Rerank with exact distances → result
```

**Operator Fusion:**
- Pipeline operators where possible
- Minimize materialization points
- Leverage SIMD/GPU batching

### 5. Graph Layer

**Property Graph Storage:**
```rust
pub struct PropertyGraph {
    // Compact CSR adjacency lists
    row_offsets: Vec<u64>,
    col_indices: Vec<NodeId>,
    edge_types: Vec<EdgeTypeId>,

    // Columnar property storage
    node_labels: LabelIndex,        // Node → Labels[]
    node_props: PropertyStore,      // (Node, Key) → Value
    edge_props: PropertyStore,      // (Edge, Key) → Value
}
```

**Cypher Subset:**
```cypher
// Supported (transpiled to IR)
MATCH (a:Person)-[:KNOWS*1..3]->(b:Person)
WHERE a.location WITHIN SPHERE(x, y, z, radius)
  AND b.embedding <-> $vec K 10
RETURN b.name, b.score

// Supported Operators:
// - MATCH → GraphExpand (read-only pattern matching)
// - WHERE → Filters (spatial, vector, scalar predicates)
// - RETURN → Project (output selection)
// - WITH → Intermediate binding (pipeline stage)
// - MERGE → Upsert semantics (create if not exists, match if exists)
// - CREATE → Node/edge creation
// - DELETE → Node/edge deletion (with dangling edge prevention)
// - SET → Property updates
// - REMOVE → Property/label removal

// Phase 3.2 Scope:
// ✅ MATCH, WHERE, RETURN, WITH (read queries)
// ✅ CREATE (basic mutations)
// ⏳ MERGE (Phase 3.3 - requires upsert transaction logic)
// ⏳ DELETE (Phase 3.3 - requires cascade/constraint checking)
// ⏳ SET, REMOVE (Phase 3.3 - property mutations)
```

**Mutation Safety:**
- DELETE enforces referential integrity (prevent dangling edges)
- MERGE uses CAS (Compare-And-Swap) for race-free upserts
- All mutations go through WAL for durability

**Traversal Operators:**
```rust
pub enum TraversalOp {
    Expand {
        labels: Vec<LabelId>,
        edge_types: Vec<EdgeTypeId>,
        direction: Direction,
        min_depth: usize,
        max_depth: usize,
    },
    Filter {
        spatial: Option<SpatialPredicate>,
        vector: Option<VectorPredicate>,
        scalar: Vec<ScalarPredicate>,
    },
    Project {
        fields: Vec<String>,
    },
}
```

**Octree-Prefiltered Traversals:**
- Geo-bounded graph queries use octree to prune search space
- Example: "Find paths within 5km radius" → octree first, then graph

### 6. Interop Adapters

**Foreign Collections (FDW-like):**
```rust
pub trait ForeignDataWrapper {
    fn scan(&self, predicates: &[Predicate]) -> Result<RowIterator>;
    fn insert(&mut self, row: Row) -> Result<()>;
    fn cost_estimate(&self, stats: &Statistics) -> CostEstimate;
}

// Implementations:
impl ForeignDataWrapper for QdrantAdapter { /* ... */ }
impl ForeignDataWrapper for Neo4jAdapter { /* ... */ }
impl ForeignDataWrapper for PostgresAdapter { /* ... */ }
```

**Background Sync Jobs:**
- Ingest from external sources into native formats
- Scheduled or triggered by data changes
- Incremental updates where possible
- Full rebuild option for schema changes

---

## Rollout Plan (Safe, Incremental)

### Phase 0: Safety Net (2-3 weeks)

**Goal**: Ensure current system is rock-solid before extensions.

**Deliverables:**
- [ ] Finish MVCC visibility map implementation
- [ ] Comprehensive fuzz tests for MVCC
- [ ] Crash-recovery tests with WAL replay
- [ ] Torn-page simulation tests
- [ ] Lock baseline benchmarks for current geo kernels

**Success Criteria:**
- ✅ Zero MVCC visibility bugs in fuzz tests
- ✅ 100% crash recovery success rate
- ✅ Baseline benchmarks documented

---

### Phase 1: WAL & Checkpoints (3-4 weeks)

**Goal**: Production-grade durability foundation.

**Deliverables:**
- [ ] Logical WAL records for page/index operations
- [ ] Group commit for batched fsync
- [ ] Checkpoint mechanism with consistent snapshots
- [ ] PITR (Point-in-Time Recovery) support
- [ ] Hot-standby read-only mode

**Testing:**
- [ ] Snapshot & PITR tests
- [ ] Crash injection at every WAL boundary
- [ ] Replica lag monitoring

**Success Criteria:**
- ✅ Recovery time < 10s for 1GB database
- ✅ Zero data loss on crash
- ✅ Hot standby lag < 100ms

---

### Phase 2: Vector Module (6-8 weeks)

**Goal**: Native vector indexing with hybrid filtering.

**Deliverables:**

**2.1: HNSW Foundation (3-4 weeks)**
- [ ] HNSW index implementation (CPU-first)
- [ ] IR operator: `VectorProbe(k, ef, metric)`
- [ ] Scalar filter pushdown (prefilter before ANN)
- [ ] Parity tests vs FAISS baselines

**2.2: IVF & Quantization (3-4 weeks)**
- [ ] IVF-Flat implementation
- [ ] IVF-PQ with codebook training
- [ ] Background rebuild jobs
- [ ] PQ codebook checkpointing in WAL with MVCC versioning

**PQ Codebook MVCC:**
```rust
pub struct PQCodebook {
    version: u64,           // MVCC version for codebook
    trained_at_ts: TxnTs,   // Timestamp when trained
    centroids: Vec<Vec<f32>>, // Actual codebook data
}
```
- Old snapshots use old codebooks (immutable, versioned)
- New queries use latest codebook after retraining
- WAL records codebook updates with version tracking
- Garbage collection removes old codebooks when no snapshot references them

**2.3: GPU Acceleration (Optional, see VECTOR-INDEXING-ROADMAP.md)**
- [ ] GPU kernels (ROCm primary, Vulkan fallback)
- [ ] Device memory management
- [ ] MVCC on device (epoch fences)

**Testing:**
- [ ] Recall@k targets vs FAISS/Qdrant baselines
  - HNSW: Recall@10 ≥ 0.95
  - IVF-Flat: Recall@10 ≥ 0.90
  - IVF-PQ: Recall@10 ≥ 0.85
- [ ] GPU parity tests (if enabled)
- [ ] Hybrid filter performance benchmarks

**Success Criteria:**
- ✅ Recall targets met
- ✅ p95 latency < 2ms for 1M vectors
- ✅ GPU path optional but validated

---

### Phase 3: Graph Layer (5-6 weeks)

**Goal**: Property graph with octree-aware traversals.

**Deliverables:**

**3.1: Storage & Indexing (2-3 weeks)**
- [ ] Compact CSR property graph store
- [ ] Label indexing (bitmap indexes)
- [ ] Property storage (columnar sidecars)
- [ ] Graph mutation WAL records

**3.2: Traversal Operators (2-3 weeks)**
- [ ] `GraphExpand` operator (fixed/variable-length)
- [ ] Octree-prefiltered traversals
- [ ] Bidirectional BFS
- [ ] Path materialization

**3.3: Cypher Subset (1-2 weeks)**
- [ ] Parser for MATCH/WHERE/RETURN
- [ ] Transpiler to IR
- [ ] Variable-length path patterns
- [ ] Basic aggregations (COUNT, SUM, AVG)

**Algorithm Pack v1:**
- [ ] k-hop neighbors (leverage existing OAKN)
- [ ] Shortest path (hook existing G3-A*)
- [ ] Connected components
- [ ] Community detection (Louvain) - later phase

**Testing:**
- [ ] Property graph CRUD operations
- [ ] Cypher query correctness suite
- [ ] Octree-graph integration tests
- [ ] Variable-length path benchmarks

**Success Criteria:**
- ✅ Cypher subset covers 80% of common patterns
- ✅ Graph traversal respects spatial bounds
- ✅ Path finding uses G3-A* when spatial-aware

---

### Phase 4: Planner Integration (4-5 weeks)

**Goal**: Unified cost-based query planning.

**Deliverables:**

**4.1: Statistics & Costing (2-3 weeks)**
- [ ] Sampling-based statistics collection
- [ ] Histograms for scalar columns
- [ ] Spatial density estimates
- [ ] Degree distribution for graph
- [ ] PQ recall curves
- [ ] Cost calibration framework

**4.2: Multi-Index Plans (2-3 weeks)**
- [ ] Plan enumeration with multiple indexes
- [ ] Cost comparison: octree → vector → graph
- [ ] Pipeline fusion opportunities
- [ ] Parallel execution plans

**Testing:**
- [ ] End-to-end hybrid queries
- [ ] Golden benchmarks for each query class:
  - Geo-bounded semantic search
  - Graph-seeded vector search
  - Vector-seeded pathfinding
- [ ] Plan stability tests (same query → same plan)

**Success Criteria:**
- ✅ Planner picks optimal index combination
- ✅ Hybrid queries 10x faster than sequential scan
- ✅ `EXPLAIN ANALYZE` shows accurate costs

---

### Phase 5: Ops & Replication (3-4 weeks)

**Goal**: Production operational features.

**Deliverables:**

**5.1: Replication (2-3 weeks)**
- [ ] Read replicas via WAL streaming
- [ ] Snapshot shipping for ANN/graph artifacts
  - HNSW layers
  - PQ codebooks
  - Graph CSR structure
- [ ] Replica lag monitoring
- [ ] Automatic failover (optional)

**5.2: Online Operations (1-2 weeks)**
- [ ] Online index rebuilds (copy-on-write)
- [ ] Zero-downtime schema changes
- [ ] Background compaction for all index types
- [ ] Vacuum for tombstone removal

**5.3: Observability (1-2 weeks)**
- [ ] Distributed tracing integration
- [ ] Metrics export (Prometheus format)
- [ ] Query plan visualization
- [ ] `EXPLAIN ANALYZE` detailed output
- [ ] Slow query log

**Success Criteria:**
- ✅ Replica lag < 100ms
- ✅ Online rebuild completes without blocking
- ✅ Full observability for all query stages

---

## Example Hybrid Queries (What This Unlocks)

### 1. Geo-Bounded Semantic Search

**Query:**
> "Find top-k semantically similar POIs to this embedding within 2 km and active in last 24 h."

**SQL/Cypher:**
```cypher
MATCH (p:POI)
WHERE ST_Distance(p.location, POINT($x, $y, $z)) < 2000
  AND p.last_active > NOW() - INTERVAL '24 hours'
  AND p.embedding <-> $query_vec K 10
RETURN p.name, p.description, p.similarity_score
```

**Execution Plan:**
```
1. Octree radius query → C1 (spatial filter, ~1000 candidates)
2. Temporal filter → C2 (timestamp index, ~500 candidates)
3. Intersect C1 ∩ C2 → C3 (~300 candidates)
4. ANN probe (HNSW) on C3 → top-10 (vector filter)
5. Exact rerank with Euclidean distance → result
```

**Performance:**
- Octree prunes 99% of data (1000/1M nodes)
- Temporal filter adds 50% selectivity
- ANN on 300 candidates: <1ms
- **Total: <2ms p95**

---

### 2. Graph-Seeded Vector Search

**Query:**
> "From this subgraph (label='research' within 3 hops), find embeddings closest to query vector."

**SQL/Cypher:**
```cypher
MATCH (start:Organization {id: $org_id})-[:COLLABORATES*1..3]-(paper:Paper)
WHERE paper.label = 'research'
WITH COLLECT(paper) AS candidates
UNWIND candidates AS p
WHERE p.embedding <-> $query_vec K 20
RETURN p.title, p.abstract, p.similarity_score
ORDER BY p.similarity_score DESC
LIMIT 20
```

**Execution Plan:**
```
1. Graph expand from start (3-hop BFS, label-filtered) → C1 (~1000 papers)
2. Degree-capped expansion (avoid hubs) → C2 (~500 papers)
3. ANN on C2 embeddings → top-20 (vector filter)
4. Sort by score → result
```

**Performance:**
- Graph traversal with degree cap: <5ms
- ANN on 500 candidates: <1ms
- **Total: <6ms p95**

---

### 3. Vector-Seeded Pathfinding with 3D Constraints

**Query:**
> "Find shortest 3D route between sites whose descriptions are similar to X."

**SQL/Cypher:**
```cypher
MATCH (s:Site)
WHERE s.embedding <-> $query_vec K 10
WITH s AS candidates
MATCH path = shortestPath((a:Site)-[:ROAD*]-(b:Site))
WHERE a IN candidates AND b IN candidates
  AND ALL(node IN nodes(path) WHERE node.elevation < $max_elevation)
RETURN path, length(path) AS distance
ORDER BY distance ASC
LIMIT 5
```

**Execution Plan:**
```
1. ANN probe → top-10 sites (vector seed)
2. For each pair (a, b) in candidates:
   a. Run G3-A* with 3D cost field (elevation constraint)
   b. Octree-aware cost function (geometric pruning)
3. Sort paths by total distance → top-5
```

**Performance:**
- ANN seed: <1ms
- G3-A* per pair (10 choose 2 = 45 pairs): ~2ms each
- Parallel execution: ~10ms total
- **Total: <12ms p95**

---

## Guardrails to Avoid Regressions

### 1. Feature Flags

```rust
pub struct FeatureFlags {
    pub vector_indexing: bool,      // Default: false
    pub graph_layer: bool,           // Default: false
    pub foreign_data_wrappers: bool, // Default: false
    pub advanced_planner: bool,      // Default: false
}
```

**Deployment Strategy:**
- All new features **default off** (opt-in per deployment)
- Feature detection in planner (skip if disabled)
- Runtime configuration (no recompile needed)

### 2. Contract Tests

**Golden Query Suite:**
- Current geo queries must match baseline speed/outputs within tolerance
- Run on every PR that touches planner or indexes
- Tolerance: ±5% latency, exact output match

**Test Categories:**
- Spatial queries (octree-only)
- Temporal queries (MVCC snapshots)
- Graph queries (existing G3-A*, VFBFS, etc.)
- Hybrid spatial-temporal

### 3. Cold Path Stays Cold

**Principle**: If a query uses **none** of the new operators, planner must **never inject them**.

**Enforcement:**
- Planner only considers new indexes if predicates match
- Cost model includes "zero cost" for unused indexes
- Test suite verifies no unexpected operator injection

### 4. Module Boundaries

**Code Quality Standards:**
- **≤300 lines per file** (strict enforcement)
- **No TODO/FIXME comments** (create issues instead)
- **100% test coverage** for new modules
- **TDD throughout** (tests first)

**Module Structure:**
```
src/
├── vector/          # Vector indexing (HNSW, IVF, PQ)
│   ├── hnsw/
│   ├── ivf/
│   ├── pq/
│   └── mod.rs
├── graph/           # Property graph layer
│   ├── store/
│   ├── traversal/
│   ├── cypher/
│   └── mod.rs
├── planner/         # Query planner
│   ├── ir.rs        # Intermediate representation
│   ├── cost.rs      # Cost model
│   ├── optimizer.rs # Plan optimization
│   └── mod.rs
└── fdw/             # Foreign data wrappers
    ├── qdrant.rs
    ├── neo4j.rs
    └── mod.rs
```

---

## Minimal First PRs (High-Impact, Low-Risk)

### PR #1: WAL Module + Replay Harness (Week 1-2)

**Files:**
- `src/storage/wal.rs` (~250 lines)
- `tests/wal_replay_tests.rs` (~200 lines)
- `tests/crash_fuzz_tests.rs` (~150 lines)

**What It Does:**
- Logical WAL record types
- Write-ahead protocol
- Replay on startup
- Crash injection tests

**Risk**: Low (doesn't touch existing code paths)
**Impact**: Foundation for all durability features

---

### PR #2: HNSW with CPU-Only (Week 3-6)

**Files:**
- `src/vector/hnsw/core.rs` (~300 lines)
- `src/vector/hnsw/index.rs` (~250 lines)
- `tests/vector/hnsw_parity_tests.rs` (~200 lines)

**What It Does:**
- Pure-CPU HNSW implementation
- Scalar filter pushdown
- ANN parity tests vs FAISS

**Risk**: Low (feature-flagged, opt-in only)
**Impact**: Unlocks semantic search

---

### PR #3: Planner IR Extensions (Week 7-8)

**Files:**
- `src/planner/ir.rs` additions (~100 lines)
- `src/planner/cost.rs` additions (~150 lines)
- `tests/planner/ir_tests.rs` (~100 lines)

**What It Does:**
- `VectorProbe` operator
- `GraphExpand` operator
- Cost interfaces for new index types

**Risk**: Medium (touches planner, requires careful review)
**Impact**: Enables hybrid query plans

---

### PR #4: Graph Store + Basic MATCH (Week 9-12)

**Files:**
- `src/graph/store.rs` (~300 lines)
- `src/graph/cypher/parser.rs` (~250 lines)
- `src/graph/cypher/transpiler.rs` (~200 lines)
- `tests/graph/match_tests.rs` (~150 lines)

**What It Does:**
- Compact CSR property graph storage
- Labels/properties columnar sidecars
- Basic MATCH transpiler to IR

**Risk**: Low (new module, no changes to existing code)
**Impact**: Unlocks graph pattern matching

---

## Timeline Summary

| Phase | Duration | Key Deliverables |
|-------|----------|------------------|
| **Phase 0: Safety Net** | 2-3 weeks | MVCC fuzz tests, crash recovery, baselines |
| **Phase 1: WAL & Checkpoints** | 3-4 weeks | WAL replay, PITR, hot standby |
| **Phase 2: Vector Module** | 6-8 weeks | HNSW, IVF, PQ, GPU optional |
| **Phase 3: Graph Layer** | 5-6 weeks | Property graph, Cypher subset, algorithms |
| **Phase 4: Planner Integration** | 4-5 weeks | Cost model, multi-index plans, benchmarks |
| **Phase 5: Ops & Replication** | 3-4 weeks | Replicas, online ops, observability |

**Total Estimate**: 23-30 weeks (depends on team size and GPU scope)

---

## Success Criteria

### Functional
- ✅ All existing geo queries work unchanged (contract tests)
- ✅ New features opt-in via feature flags
- ✅ Hybrid queries combine spatial + vector + graph correctly
- ✅ Crash recovery works for all new index types

### Performance
- ✅ No regression on existing geo queries (±5% tolerance)
- ✅ Hybrid queries 10x+ faster than sequential approaches
- ✅ Vector search: p95 < 2ms for 1M vectors
- ✅ Graph traversal: 10k edges/ms

### Quality
- ✅ TDD throughout (tests first)
- ✅ Zero TODO/FIXME comments
- ✅ 100% test coverage for new modules
- ✅ ≤300 lines per file (strict)

---

## References

### Internal
- [VECTOR-INDEXING-ROADMAP.md](./VECTOR-INDEXING-ROADMAP.md) - Native vector indexing design
- [GPU-STABILITY-FIXES-COMPLETE.md](./GPU-STABILITY-FIXES-COMPLETE.md) - GPU infrastructure
- [CLAUDE.md](../CLAUDE.md) - Development philosophy

### External
- **PostgreSQL Internals**: WAL, MVCC, planner
- **FAISS**: ANN algorithms (HNSW, IVF, PQ)
- **Qdrant**: Hybrid filtering, operational patterns
- **Neo4j**: Property graph model, Cypher language
- **DuckDB**: Vectorized execution, adaptive filtering

---

## Notes

This roadmap prioritizes:
1. **Safety first**: Ensure current system is rock-solid
2. **Incremental adoption**: Feature flags, opt-in rollout
3. **No regressions**: Contract tests, cold path isolation
4. **Best-of-breed**: Take proven designs, adapt to 3D-native core

The goal is to build the **first 4D database** (spatial + temporal + semantic + relational) without compromising GeoGraphDB's unique 3D-first architecture.

---

**Last Updated**: 2025-11-13
**Status**: Planning Phase
**Next Step**: Phase 0 safety net (MVCC fuzz + crash recovery)
