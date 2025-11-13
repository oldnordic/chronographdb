# Native Vector Indexing Roadmap for GeoGraphDB

**Status**: Future Enhancement Plan
**Created**: 2025-11-13
**Goal**: Add native vector indexing that integrates seamlessly with GeoGraphDB's MVCC, spatial, and graph capabilities

---

## Overview

This document outlines a plan for native vector indexing in GeoGraphDB that:
- Feels "GeoGraphDB-native" (not bolted-on FAISS)
- Respects MVCC snapshot isolation
- Leverages existing SIMD optimizations
- Integrates with the query planner
- Enables 4-proximity reasoning: **semantic + relational + spatial + temporal**

---

## 1. Core Abstractions (MVCC + Planner Integration)

### Distance Metrics
We already optimize these in SIMD paths:

```rust
/// Distance kinds we already optimize in SIMD paths
#[derive(Clone, Copy)]
pub enum Metric {
    Cosine,
    L2,
    Dot,
}
```

### Vector Index Trait

```rust
pub trait VectorIndex: Send + Sync {
    fn insert(&self, vid: NodeId, vec: &[f32], ts: TxnTs) -> Result<()>;
    fn delete(&self, vid: NodeId, ts: TxnTs) -> Result<()>;
    fn search(&self, q: &[f32], k: usize, budget_us: u64, snap: Snapshot) -> Result<Vec<(NodeId, f32)>>;
    fn flush(&self) -> Result<()>;
    fn metric(&self) -> Metric;
    fn stats(&self) -> IndexStats;
}
```

**Key Properties:**
- **Snapshot-aware**: `search(.., snap)` uses MVCC visibility (no phantom reads)
- **Txn-aware**: inserts/deletes log delta records (append-only), visible after commit
- **Budget-aware**: `budget_us` lets the planner trade recall vs. latency (auto-tunes `efSearch`)

---

## 2. HNSW Implementation ("Done Right", Native)

### Module Structure
**Location**: `src/vector/hnsw/`

### Index File Layout (Append-Friendly)

```
header          (metric, dims, M, efC, seed)
nodes.bin       (ID → level, offsets)
links.lN.bin    (per level, packed neighbor lists)
vecs.f32        (SoA or AoS selectable; SoA for SIMD)
delta.log       (MVCC ops; compacted by background task)
```

### Distance Kernels
- Reuse your SIMD fused path (AVX2/AVX-512) for L2/Dot/Cosine
- Fall back to scalar "cold" path
- Already optimized in existing codebase

### Concurrency Model
- **Per-level sharded locks** on graph mutation
- **Read-mostly lock-free search** with epoch pinning → consistent with MVCC snapshot
- Leverages existing crossbeam-epoch patterns

### Compaction Strategy
- **Background "delta squasher"** merges `delta.log` into level files at safe epochs
- Uses your **WAL epoch manager** to pick stable cutovers
- Zero downtime, incremental consolidation

---

## 3. Dynamic Index Selection ("HNSW-Dynamic" Policy)

Different data types want different knobs. Add a policy layer:

```rust
pub struct IndexPolicyInput {
    dims: usize,
    cardinality: u64,
    write_rate: f64,     // inserts/sec
    skew: f64,           // Zipf s estimate
    latency_slo_us: u64, // p95 target
    metric: Metric,
    dtype: DataTypeHint, // Text, Code, Image, Sensor, …
}

pub struct HnswParams {
    pub m: usize,
    pub ef_c: usize,
    pub ef_s_base: usize,
    pub levels_max: u8,
}

pub trait IndexPolicy {
    fn choose(&self, in_: &IndexPolicyInput) -> HnswParams;
}
```

### Shipped Profiles (Overrideable)

| Profile | M | efC | efS base | Use Case |
|---------|---|-----|----------|----------|
| **Text768** | 32 | 300 | 64 | Text embeddings (rerank 2×K) |
| **Code1536** | 48 | 400 | 80 | Code embeddings (hubby graphs) |
| **Image512** | 24 | 200 | 48 | Image vectors (lower write cost) |

### Adaptive efSearch
- Tiny PID controller on p95 latency
- Tune up/down live to hit latency SLO
- Auto-balances recall vs performance

---

## 4. MVCC Integration (First-Class Citizen)

### Write Path (on commit)
1. **WAL append** (already implemented)
2. **MVCC visibility timestamp**
3. **Enqueue** `IndexMutation{Insert|Delete}`
4. Index applier thread applies in order

### Read Path
- Query pins snapshot `snap.ts`
- Index search **filters neighbors** whose:
  - Latest version ≤ `snap.ts`
  - Not tombstoned
- Zero phantom reads, consistent snapshots

### Crash Safety
- Index recovers by **replaying WAL-backed `delta.log`**
- Replays up to last durable epoch
- Leverages existing ARIES recovery infrastructure

---

## 5. Cache Strategy (Hot Vectors & Neighbor Lists)

### Vector Cache
- **SoA pages** of `vecs.f32` in LRU
- Aligns with existing L1/L2/L3 cache hierarchy

### Neighbor Cache
- **Top-level enterpoints** + first 2 hops for hot nodes
- Huge win on **Zipf workloads** (real-world access patterns)

### Rerank Cache
- Small **ring buffer** of recent candidate sets
- Avoid recomputing distances during multi-hop hybrid queries
- Minimal memory overhead, massive speedup

---

## 6. Planner Integration: Hybrid "Vector → Graph"

### New Logical Operator

```rust
VectorKnn {
    source: NodeType,
    vector_col: String,
    qvec: Vec<f32>,
    k: usize,
    metric: Metric,
}
```

### Physical Plan

```
HNSWScan + SIMD Rerank
    → yields (node_id, sim)
    → seeds HopGraph/RagGraph
```

### Cost Model

```rust
C_total = C_vec + C_graph

where:
    C_vec = f(k, efS, dims)
    C_graph = f(hops, branching)

subject to: latency ≤ SLO
```

### Example Query (Cypher-ish)

```cypher
// Seed with semantics, then reason relationally
MATCH (q:Query {id:$qid})
USING VECTOR n.embedding <-> $qvec METRIC COSINE K 40 LATENCY 2000us
WITH n ORDER BY n._score DESC LIMIT 20
CALL HOPGRAPH(n, {max_depth:3, edge_type:'REFS', beam:8}) YIELD m, route
RETURN m.content, route LIMIT 10;
```

**What this does:**
1. Find 40 semantically similar nodes (2ms budget)
2. Take top 20 by score
3. Explore graph relationships (depth 3, beam 8)
4. Return results with paths

---

## 7. Testing & Benchmarks (TDD + Property-Based)

### Unit Tests
- Insertion/deletion visibility vs MVCC snapshots
- SIMD kernel parity vs scalar (NaN, odd-length)
- Distance computation correctness

### Property Tests (proptest)
- **Recall@k** stays ≥ threshold under adversarial distributions:
  - Spherical
  - Clustered
  - Zipf
- MVCC invariants preserved under concurrent ops

### Soak Tests
- Mixed write/read (90/10, 50/50) with compaction running
- **Zero lost-visibility events**
- Memory stability over 24+ hours

### Benchmark Matrix

| Dimension | Values |
|-----------|--------|
| **dims** | 256, 512, 768, 1536 |
| **N** | 50k, 200k, 1M, 8M |
| **p95 budgets** | 500µs, 2ms, 10ms |

**Metrics:**
- Recall@10, Recall@20
- p95/p99 latency
- Tail latency under compaction
- Throughput (QPS)

**Compare Against:**
- Baseline: Sequential scan + SIMD
- Industry: FAISS (external baseline)

---

## 8. GPU Support (Optional, Modular, Honest)

Keep it **modular** and **honest** - no Frankenstein code:

```
vector/kernels/cpu_simd.rs    (default, always works)
vector/kernels/gpu.rs          (feature-gated, real ROCm/Vulkan)
```

**GPU scope (distance batch + rerank only):**
- Batch distance computations (10k+ vectors)
- Reranking top-K candidates
- **Search graph stays CPU** to preserve:
  - Determinism
  - MVCC semantics
  - Graph traversal correctness

**Not GPU:**
- HNSW graph construction
- MVCC visibility checks
- Delta log management

---

## 9. Minimal API Surface (Clean & Durable)

### DDL (Index Creation)

```sql
CREATE VECTOR INDEX idx_docs_vec
ON Doc(embedding)
USING HNSW (
    METRIC COSINE,
    DIMS 768,
    PROFILE "Text768",
    SLO_P95_US 2000
);
```

### DML (Implicit via Node Updates)

```rust
// Planner ties node property write → index mutation with txn ts
db.insert_node(x, y, z, props! {
    "embedding" => vec![...],  // Auto-indexed
    "content" => "...",
})?;
```

### Query (Builder API)

```rust
db.vector()
    .on("Doc", "embedding")
    .metric(Metric::Cosine)
    .k(40)
    .latency_budget_us(2_000)
    .search(&qvec, snapshot)?
    .then_hopgraph(|h| {
        h.depth(3)
         .beam(8)
         .edge("REFS")
    })?
```

---

## What You Get

### 1. Native, MVCC-Consistent Semantic Search
- No FAISS, no glue code
- Respects snapshot isolation
- Zero phantom reads

### 2. Dynamic HNSW Tuning
- Per data type (text, code, images)
- Adaptive to latency SLO
- Automatic parameter selection

### 3. SIMD-Accelerated Distance Math
- Leverage existing AVX2/AVX-512 investment
- CPU fallback always works
- GPU optional for batch ops

### 4. Planner-Aware Hybrid Queries
- Combine semantic + relational + spatial + temporal
- Cost-based optimization
- Latency budget enforcement

### 5. Path to 4-Proximity Reasoning

```
┌─────────────┐
│  Semantic   │  (Vector similarity)
│  Relational │  (Graph connectivity)
│  Spatial    │  (3D coordinates - existing)
│  Temporal   │  (MVCC timestamps - existing)
└─────────────┘
     ↓
  Unified Query Engine
```

---

## Implementation Phases

### ⚙️ Phase 0: Skeleton (1-2 weeks)

**Goal**: Minimal vertical slice that proves the contract between MVCC and the vector index.

**Deliverables:**
- [ ] `VectorIndex` trait + stub implementation that logs ops to `delta.log`
- [ ] End-to-end test: `begin → insert → commit → search → snapshot rollback`
- [ ] Confirms isolation & WAL replay semantics work

**Why**: Validates the hardest correctness property first.

**Success Criteria:**
- ✅ Snapshot isolation preserved in stub
- ✅ WAL replay reconstructs vector state
- ✅ Zero phantom reads under concurrent test

---

### ⚗️ Phase 1: Core HNSW Engine (4-6 weeks)

**Goal**: Working CPU-only index with deterministic insert/search.

**Steps:**
1. [ ] Implement `vector/hnsw_core.rs` using existing SIMD kernels
2. [ ] Use per-level shard mutexes; read path lock-free with epoch pinning
3. [ ] Add minimal serialization format (`vecs.f32`, `links.lN.bin`)
4. [ ] Unit + property tests for distance parity and snapshot visibility

**Exit Criteria:**
- ✅ Recall@10 ≥ 0.95 vs. brute force on 50k vectors
- ✅ Zero phantom reads under concurrent writes
- ✅ SIMD parity tests pass (NaN, odd-length, denormals)

---

### 🧩 Phase 2: Planner & Policy (3-4 weeks)

**Goal**: Connect to query planner + introduce dynamic profiles.

**Steps:**
1. [ ] Integrate `VectorKnn` logical op, cost model, and DDL parser
2. [ ] Implement `IndexPolicy → HnswParams` mapping
3. [ ] Add runtime knob for latency SLO auto-tuning (PID controller skeleton)

**Exit Criteria:**
```cypher
MATCH (d:Doc)
USING VECTOR d.embedding <-> $qvec K 10
CALL HOPGRAPH(d, {depth:2}) YIELD m
RETURN m;
```
runs end-to-end with cost plan visible in `EXPLAIN`.

**Success Criteria:**
- ✅ Planner routes queries through `VectorKnn`
- ✅ Cost model respects latency budget
- ✅ Dynamic profiles select correct HNSW params

---

### 🚀 Phase 3: Delta Compaction + Cache (3-4 weeks)

**Goal**: Durability and performance parity.

**Steps:**
1. [ ] Background task merges `delta.log` into level files safely via WAL epochs
2. [ ] Implement SoA page cache for `vecs.f32`
3. [ ] Introduce neighbor-list micro-cache and rerank cache

**Benchmark Targets:**
- N ∈ {200k, 1M}
- p95 < 2ms
- Recall ≥ 0.9
- No lost visibility events

**Success Criteria:**
- ✅ Compaction runs without blocking reads
- ✅ Cache hit rate >80% on Zipf workload
- ✅ p95 latency meets SLO

---

### ⚡ Phase 4: GPU Path (Mandatory for Production) (6-8 weeks)

**Goal**: GPU-first architecture with MVCC coherence.

**GPU-First Design Principles:**
1. **No Frankenstein**: Single transactional heartbeat, single recovery path
2. **MVCC on Device**: Snapshot filters baked into kernels
3. **Epoch-Safe**: Device mutations fenced after WAL+commit

#### 4.1: Device Model (Epoch-Safe)

```rust
pub struct GpuEpochFence {
    /// Every query pins an MVCC snapshot ts and carries a fence
    /// Kernels only read vecs/links ≤ ts
}

pub struct GpuMutRing {
    /// Append-only device queue mirroring delta.log
    /// Host commits → WAL fsync → enqueue device mutation → fence advance
    /// On crash: replay host WAL and reseed device state
    /// NO GPU-ONLY TRUTH
}
```

#### 4.2: Memory Layout (Resident on GPU)

```
Vectors:       SoA float32[dims][N]  (coalesced loads, SIMD fallback)
HNSW Levels:   CSR adjacency:
               - row_ptr[L+1]
               - col_idx[E]
               - level_of[N]
Hopcache:      Top-level entry set (device constant memory)
Tombstones:    Bitset per snapshot range (Roaring-like on host, bitmap on device)
Rerank Cache:  Recent candidate IDs + distances (device global)
```

#### 4.3: Kernels (ROCm Primary, Vulkan Compute Fallback)

**Implemented Kernels:**
1. **dist_batch(q, X)**: L2/Dot/Cosine
   - CTA-tiled, warp reductions
   - Supports efS adaptive window

2. **hnsw_enterpoints(q)**: Parallel greedy descent
   - Top level → seed beam

3. **hnsw_beam_search(q)**: Frontier expansion
   - Warp-cooperative heaps (shared mem)
   - Visited bitset, CSR neighbors
   - Direction-optimized relax (skip tombstoned/ts>snap)

4. **rerank_topk(q, C)**: Exact pass on K·α candidates
   - SIMD-equivalent results

5. **normalize / pq_encode** (optional): Precompute unit norms / PQ

**Mutation Strategy:**
- Graph mutation on CPU initially (deterministic, simpler)
- Search + distance on GPU from day one
- Later: batch insert-merge on GPU with host arbiter

#### 4.4: Planner & Scheduling

**Cost Model Picks GPU When:**
```
dims ≥ 256 ∨ K ≥ 20 ∨ N ≥ 50k ∨ p95_SLO ≤ 2ms
```

**Pipelined Streams:**
1. **H2D stage**: Queries & seeds (pinned host buffers)
2. **Search stage**: enterpoints → beam_search → rerank
3. **D2H stage**: IDs+scores → HopGraph on CPU (or GPU later via batched BFS)

**Batching:**
- Group queries by dims/profile to maximize occupancy
- PID tunes efSearch to hit SLO

#### 4.5: MVCC Correctness on Device

**Snapshot Filter in Kernels:**
```rust
visible = (version[id] ≤ snap_ts) && !tombstone[id]
```

**Epoch Fences:**
- Queries record `snap_ts`
- Device mutation kernels fenced after WAL+commit
- Searches never see future ts

**Recovery:**
1. Map vecs/links from disk
2. Replay `delta.log` to device via `GpuMutRing`
3. Advance `GpuEpochFence` to stable epoch

#### 4.6: Failure Modes & Guardrails

| Failure | Mitigation |
|---------|-----------|
| **OOM** | Spill lowest levels to CPU SIMD; planner degrades gracefully |
| **Driver Reset** | Device state rebuilt from WAL/segments; in-flight queries aborted (retry at same snapshot) |
| **Hot Compaction** | Low-pri stream with admission control; fences prevent visibility jumps |
| **Device State Corruption** | Periodic checksum validation of device state vs host WAL; detect corruption, rebuild from WAL, continue |

**Corruption Detection Strategy:**
- Compute checksums of device buffers (vectors, HNSW links, tombstones) periodically
- Compare against host-side WAL checksums
- On mismatch: log corruption event, rebuild device state from WAL, resume operations
- Graceful degradation: fall back to CPU path during rebuild

#### 4.7: GPU APIs (Clean + Testable)

```rust
pub trait VectorIndex {
    fn search_gpu(&self, q: &[f32], k: usize, slo_p95_us: u64, snap: Snapshot)
        -> Result<Vec<(NodeId, f32)>>;

    fn insert_commit(&self, id: NodeId, v: &[f32], ts: TxnTs) -> Result<()>;
    fn delete_commit(&self, id: NodeId, ts: TxnTs) -> Result<()>;
    fn flush(&self) -> Result<()>;
}

// Planner operator
VectorKnn {
    metric: Metric,
    dims: usize,
    k: usize,
    slo_us: u64,
    device: PreferGpu  // mandatory in production
}
```

**DDL Example:**
```sql
CREATE VECTOR INDEX idx_doc_vec
ON Doc(embedding)
USING HNSW (
    METRIC COSINE,
    DIMS 768,
    PROFILE "Text768",
    DEVICE GPU,  -- mandatory for production
    SLO_P95_US 2000
);
```

#### 4.8: TDD + Benchmarks (GPU Included)

**Parity Tests:**
- [ ] GPU vs CPU SIMD distances (NaN/odd-length/denormals)
- [ ] Identical results for all distance metrics

**MVCC Tests:**
- [ ] Snapshot invisibility on device (inject future-ts, ensure filtered)
- [ ] Zero phantom reads under concurrent GPU operations
- [ ] Crash recovery with device state replay

**Recall/Latency Matrix:**
- **dims** ∈ {256, 512, 768, 1536}
- **N** ∈ {200k, 1M, 8M}
- **K** ∈ {10, 40}

**Targets:**
- ✅ Recall@K ≥ 0.9
- ✅ p95 ≤ SLO
- ✅ Zero phantom reads
- ✅ Stable under compaction

**Stress Tests:**
- [ ] 50/50 read-write with periodic GPU rebuilds of top levels only

#### 4.9: GPU Phase Breakdown

**P0 (2-3 weeks): GPU Runtime Foundation**
- [ ] GPU runtime & memory manager
- [ ] `dist_batch` + `rerank` kernels
- [ ] Parity tests (CPU vs GPU)

**P1 (2-3 weeks): GPU HNSW Search**
- [ ] GPU `enterpoints` + `beam_search` over CSR HNSW (read-only)
- [ ] Host mutations → device deltas
- [ ] MVCC snapshot filters in kernels

**P2 (2-3 weeks): Adaptive Tuning + Batching**
- [ ] Adaptive efSearch PID
- [ ] Multi-stream batching
- [ ] Planner cost model with `DEVICE=GPU` default

**P3 (Optional, 2-3 weeks): Device-Side Mutations**
- [ ] Device-side batched insert-merge
- [ ] Host as arbiter for ordering

**P4 (Optional, 2-3 weeks): GPU HopGraph**
- [ ] GPU batched BFS on CSR edges
- [ ] Snapshot filters for graph traversal

**Why This Satisfies "GPU Mandatory":**
1. Queries run **entirely on GPU** (distance, enter, beam, rerank) from P1
2. MVCC preserved via **epoch fences** and **snapshot filters** inside kernels
3. **No sidecars, no FAISS**: Single transactional heartbeat, single recovery path
4. GPU is the **default execution path** for vector operations

---

### Phase 5: Production Hardening (2-3 weeks)

**After GPU Integration:**
- [ ] Property-based tests (CPU + GPU paths)
- [ ] 24+ hour soak tests with compaction
- [ ] Performance optimization (both CPU and GPU)
- [ ] Comprehensive documentation

**Total Estimate**:
- **CPU-Only Path**: 14-18 weeks
- **GPU-First Path**: 18-26 weeks (recommended for production)

---

## Success Criteria

### Functional
- ✅ MVCC snapshot isolation preserved
- ✅ No phantom reads under concurrent writes
- ✅ Crash recovery works correctly
- ✅ All tests passing (unit + property + integration)

### Performance
- ✅ p95 latency ≤ configured SLO
- ✅ Recall@10 ≥ 0.95 for standard benchmarks
- ✅ Throughput comparable to FAISS for pure vector ops
- ✅ 10x+ faster than sequential scan for k-NN

### Quality
- ✅ TDD throughout (tests first)
- ✅ No shortcuts (real implementations)
- ✅ Zero warnings (clippy clean)
- ✅ Comprehensive documentation

---

## References

### Internal
- [CLAUDE.md](../CLAUDE.md) - Project development philosophy
- [CPU-OPTIMIZATION-GUARDRAILS.md](./CPU-OPTIMIZATION-GUARDRAILS.md) - Performance standards
- [GPU-STABILITY-FIXES-COMPLETE.md](./GPU-STABILITY-FIXES-COMPLETE.md) - GPU infrastructure

### External
- **HNSW Paper**: "Efficient and robust approximate nearest neighbor search using Hierarchical Navigable Small World graphs" (Malkov & Yashunin, 2018)
- **SIMD Distance**: AVX2/AVX-512 optimization patterns
- **MVCC**: PostgreSQL's snapshot isolation model
- **DiskANN**: Microsoft's SSD-resident ANN index (inspiration for disk layout)

---

## Notes

This roadmap prioritizes:
1. **Correctness** over speed (MVCC first)
2. **Integration** over features (planner-aware from day 1)
3. **Simplicity** over cleverness (clean abstractions)
4. **Testing** over shipping (TDD throughout)

The goal is to build something that feels **inevitable** in retrospect - not bolted on, but naturally part of GeoGraphDB's architecture.

---

**Last Updated**: 2025-11-13
**Status**: Planning Phase
**Next Step**: Prototype `VectorIndex` trait + basic HNSW
