# PRD: Phase A - Spacetime Infrastructure

## PRD ID: 0019
## Parent PRD: 0018 (4D Spacetime Upgrade)
## Phase: A (Infrastructure)
## Timeline: Weeks 1-2

## Introduction/Overview

Phase A establishes the foundational infrastructure for 4D spacetime operations in ChronographDB. This phase implements the core data structures and systems that all subsequent phases depend on:

- **Temporal Edge Buffer (TEB)**: Append-only log for complete mutation history
- **ST-Octree**: 4D spatial-temporal index with morton4 encoding
- **TC-MVCC**: Temporal-Causal Multi-Version Concurrency Control

These components provide the storage, indexing, and concurrency primitives needed for spacetime graph operations.

## Goals

1. Implement append-only TEB for durable, replayable history
2. Extend Octree to 4D (ST-Octree) with morton4 Z-order encoding
3. Upgrade MVCC to Temporal-Causal mode with branch awareness
4. Establish performance baselines for infrastructure components
5. Create verification framework for spacetime invariants

## User Stories

### Story 1: Durable Mutation History
**As a** database administrator
**I want** all node/edge mutations recorded in an immutable log
**So that** I can replay any historical state for recovery or audit

### Story 2: 4D Spatial-Temporal Queries
**As a** developer
**I want** to query nodes by both spatial coordinates and time
**So that** I can efficiently find "what existed at (x,y,z) during [t1,t2]"

### Story 3: Consistent Snapshots Across Time
**As a** application user
**I want** read transactions to see consistent snapshots at specific points in time
**So that** queries return coherent historical states

## Functional Requirements

### FR-A1: Temporal Edge Buffer (TEB)

#### FR-A1.1: Record Structure
```rust
struct TEBRecord {
    ts_ns: i128,              // Monotonic logical or hybrid clock
    branch: BranchId,         // Branch identifier
    op: TEBOp,                // Operation type
    key: NodeId | EdgeId,     // Target entity
    payload: Vec<u8>,         // Delta, RLE, or CBOR patch
}

enum TEBOp {
    InsertNode,
    UpdateNode,
    DeleteNode,
    InsertEdge,
    UpdateEdge,
    DeleteEdge,
}
```

#### FR-A1.2: Append Operations
- MUST implement `append(record: TEBRecord) -> Result<u64>` returning log offset
- MUST guarantee monotonic timestamps within each branch
- MUST use WAL group commits for durability (configurable flush interval)
- MUST fsync after each flush group

#### FR-A1.3: Replay Capability
- MUST implement `replay(branch: BranchId, t0: i64, t1: i64) -> Iterator<TEBRecord>`
- MUST support forward iteration through time ranges
- MUST handle compacted segments transparently

#### FR-A1.4: Materialization
- MUST implement `materialize(branch: BranchId, at_t: i64) -> Snapshot`
- MUST build checkpoint from TEB for fast queries
- MUST complete in <2s for 1M nodes

#### FR-A1.5: Storage Management
- MUST store TEB in segmented memory-mapped files
- Segment size: configurable (default 64MB)
- MUST support segment compaction (remove obsolete records)
- MUST maintain index: `(branch, t) -> segment_offset`

### FR-A2: ST-Octree (4D Spatial-Temporal Index)

#### FR-A2.1: 4D Morton Encoding
```rust
fn morton4_encode(x: f64, y: f64, z: f64, t: i64, resolution: u32) -> i128
fn morton4_decode(code: i128) -> (u32, u32, u32, u32)
```
- MUST interleave bits from 4 dimensions (x, y, z, t)
- MUST support configurable bit resolution (default: 32 bits per dimension)
- MUST use i128 for morton codes (128 bits total)
- MUST maintain Z-order curve properties for cache locality

#### FR-A2.2: Node Structure
```rust
struct STOctreeNode {
    bounds: STBounds,         // 4D bounding box
    morton_min: i128,
    morton_max: i128,
    children: [Option<Box<STOctreeNode>>; 16],  // 2^4 = 16 children
    points: Vec<NodePoint>,   // Leaf data
}

struct STBounds {
    x_min: f64, x_max: f64,
    y_min: f64, y_max: f64,
    z_min: f64, z_max: f64,
    t_min: i64, t_max: i64,
}
```

#### FR-A2.3: Insertion
- MUST implement `insert(node: NodePoint) -> Result<()>`
- MUST subdivide when leaf exceeds capacity (default: 256 points)
- MUST maintain morton ordering within leaves
- MUST support concurrent inserts via read-copy-update

#### FR-A2.4: Range Queries
- MUST implement `query_box(bounds: STBounds) -> Vec<NodePoint>`
- MUST implement `query_sphere(center: (f64,f64,f64,i64), radius_xyz: f64, radius_t: i64) -> Vec<NodePoint>`
- MUST prune octants that don't intersect query range
- MUST achieve ≥80% pruning on uniform 4D data

#### FR-A2.5: Storage Integration
- MUST use memory-mapped file for octree nodes
- MUST support lazy loading of subtrees
- MUST maintain index: `morton_code -> mmap_offset`

### FR-A3: TC-MVCC (Temporal-Causal MVCC)

#### FR-A3.1: Version Tuple
```rust
struct Version {
    epoch: u64,               // Global timestamp
    branch: BranchId,         // Branch identifier
    verno: u64,               // Version within branch
    vc: Option<VectorClock>,  // Optional causal tracking
}
```

#### FR-A3.2: Visibility Rules
- MUST implement visibility check:
  ```rust
  fn is_visible(version: &Version, read_epoch: u64, read_branch: BranchId) -> bool {
      version.epoch <= read_epoch && is_ancestor(version.branch, read_branch)
  }
  ```
- MUST maintain branch ancestry graph for `is_ancestor` checks

#### FR-A3.3: Transaction API
```rust
trait TCMVCCTransaction {
    fn begin(at_t: i64, branch: BranchId, mode: TxMode) -> Result<Self>;
    fn commit(self) -> Result<u64>;  // Returns allocated epoch
    fn rollback(self) -> Result<()>;
    fn snapshot(&self) -> Snapshot;
}

enum TxMode {
    Read,
    Write,
}
```

#### FR-A3.4: Epoch Allocation
- MUST allocate epochs atomically using `AtomicU64`
- MUST guarantee monotonicity: `epoch(tx_n) < epoch(tx_{n+1})`
- MUST publish epoch only after commit completes

#### FR-A3.5: Vector Clock Integration (Optional)
```rust
struct VectorClock {
    clocks: HashMap<NodeId, u64>,
}

impl VectorClock {
    fn happens_before(&self, other: &VectorClock) -> bool;
    fn concurrent_with(&self, other: &VectorClock) -> bool;
}
```
- IF vector_clock enabled in config, MUST track happens-before relationships
- MUST enforce: `vc ⊑ read_vc` for causally consistent reads

### FR-A4: Branch Management Primitives

#### FR-A4.1: Branch Metadata
```rust
struct BranchMetadata {
    id: BranchId,
    parent: Option<BranchId>,
    created_at: i64,
    tip_epoch: u64,
}
```

#### FR-A4.2: Branch Operations
- MUST implement `create_branch(parent: Option<BranchId>, name: &str) -> BranchId`
- MUST maintain immutable parent relationships
- MUST track tip epoch for each branch

#### FR-A4.3: Ancestry Queries
- MUST implement `is_ancestor(ancestor: BranchId, descendant: BranchId) -> bool`
- MUST implement `lineage(branch: BranchId) -> Vec<BranchId>` returning path to root
- MUST cache ancestry computations for performance

## Non-Functional Requirements

### Performance
- TEB append: <100μs per record (p99)
- TEB replay: ≥1M records/sec
- ST-Octree insertion: <50μs per point (p99)
- ST-Octree query: ≥80% pruning ratio
- TC-MVCC visibility check: <10ns
- Snapshot materialization: <2s for 1M nodes

### Concurrency
- TEB: lock-free appends using atomic operations
- ST-Octree: concurrent reads, RCU for updates
- TC-MVCC: zero reader-writer blocking

### Durability
- TEB: durable after fsync (configurable flush interval)
- ST-Octree: crash-recoverable from TEB replay
- TC-MVCC: epoch allocation survives crashes

### Memory
- ST-Octree: memory-mapped for large datasets
- TEB: streaming access, no need to load entire log
- TC-MVCC: constant memory per active transaction

## Acceptance Criteria

- [ ] TEB append achieves <100μs p99 latency
- [ ] TEB replay reconstructs 1M nodes in <2s
- [ ] morton4 encoding/decoding passes property tests
- [ ] ST-Octree achieves ≥80% pruning on uniform 4D data
- [ ] ST-Octree handles 10M points without OOM
- [ ] TC-MVCC passes LinCheck concurrency tests
- [ ] Visibility rules correctly implement branch ancestry
- [ ] All operations maintain invariants (verified via Kani proofs)
- [ ] Integration tests pass for TEB + ST-Octree + TC-MVCC working together
- [ ] Zero quality standard violations (no TODO, unimplemented!, etc.)

## Technical Considerations

### Morton Encoding Implementation
- Use bit manipulation for interleaving (performance critical)
- Consider SIMD for batch encoding if needed
- Verify cache-friendly Z-order properties with benchmarks

### TEB Storage Format
- Use CBOR for payload serialization (compact + schema-flexible)
- Consider LZ4 compression for cold segments
- Design for sequential writes (SSD-friendly)

### ST-Octree Memory Layout
- Align to cache lines for better performance
- Consider B+tree for morton index (better locality than HashMap)
- Use smallvec for children array (most nodes have few children)

### TC-MVCC Integration
- Reuse existing EpochManager infrastructure
- Extend DeltaBuffer to track branch information
- Add branch field to SnapshotSystem

## Success Metrics

### Functional
- ✅ All FR-A1 through FR-A4 implemented
- ✅ 100% test pass rate
- ✅ Zero compiler warnings
- ✅ API documentation complete

### Performance
- ✅ TEB append: <100μs p99
- ✅ ST-Octree pruning: ≥80%
- ✅ Snapshot materialization: <2s/1M nodes
- ✅ Memory usage: <500MB for 1M nodes

### Quality
- ✅ Kani proofs pass for morton4 and critical paths
- ✅ LinCheck verifies TC-MVCC safety
- ✅ Property tests validate TEB determinism
- ✅ Integration tests cover common workflows

## Dependencies

- Existing storage layer: `src/storage/`
- Existing concurrency primitives: `src/concurrency/`
- Existing Octree implementation: `src/spatial/octree.rs`
- morton-encoding crate (extend to 4D)
- serde_cbor for TEB payload serialization

## Open Questions

1. Should TEB use fixed-size records or variable-size with length prefix?
2. What compression algorithm for cold TEB segments? (LZ4, Zstd, Snappy)
3. Should vector clocks be always-on or feature-gated?
4. How to handle time unit conversions (ns, μs, ms) in API?
5. What is the maximum supported time range? (±292 years with i64 ns?)

## Testing Strategy

### Unit Tests
- morton4 encode/decode round-trip
- TEB append/replay correctness
- ST-Octree insert/query correctness
- TC-MVCC visibility rules
- Branch ancestry computation

### Property Tests
- morton4 maintains Z-order properties
- TEB replay produces identical state (determinism)
- ST-Octree pruning correctness (no false negatives)
- TC-MVCC serializability

### Integration Tests
- End-to-end: insert nodes → TEB → materialize → query via ST-Octree
- Concurrent: multiple writers with TC-MVCC isolation
- Recovery: crash during TEB append → replay → verify consistency

### Benchmarks
- TEB append throughput (ops/sec)
- TEB replay speed (records/sec)
- ST-Octree query latency (μs)
- TC-MVCC overhead vs single-version baseline

---

**Document Status**: Draft
**Created**: 2025-11-06
**Depends On**: PR D-0018
**Next Phase**: Phase B (Queries)
