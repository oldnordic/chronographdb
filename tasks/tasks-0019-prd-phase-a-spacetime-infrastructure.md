# Task List: Phase A - Spacetime Infrastructure

## PRD Reference
**Source**: [0019-prd-phase-a-spacetime-infrastructure.md](./0019-prd-phase-a-spacetime-infrastructure.md)
**Parent**: [0018-prd-4d-spacetime-upgrade.md](./0018-prd-4d-spacetime-upgrade.md)

## Relevant Files

### New Files (To Be Created)

- `src/storage/teb.rs` - Temporal Edge Buffer implementation
- `src/storage/teb_record.rs` - TEB record structures and serialization
- `src/storage/teb_index.rs` - TEB time-based indexing
- `src/spatial/st_octree.rs` - 4D Spatial-Temporal Octree
- `src/spatial/morton4.rs` - 4D Morton encoding/decoding
- `src/concurrency/tc_mvcc.rs` - Temporal-Causal MVCC
- `src/concurrency/branch_registry.rs` - Branch metadata and lineage
- `src/concurrency/vector_clock.rs` - Optional vector clock for causality

### Modified Files

- `src/storage/data_structures.rs` - Add 4D node structure, branch metadata
- `src/storage/manager.rs` - Integrate TEB, expose branch operations
- `src/storage/mod.rs` - Export new modules
- `src/spatial/mod.rs` - Export ST-Octree and morton4
- `src/concurrency/mod.rs` - Export TC-MVCC, branch registry
- `src/concurrency/epoch.rs` - Extend for branch-aware epoch allocation
- `Cargo.toml` - Add dependencies (serde_cbor, nalgebra if needed)

### Test Files

- `src/storage/teb_tests.rs` - TEB unit tests
- `src/spatial/st_octree_tests.rs` - ST-Octree unit tests
- `src/spatial/morton4_tests.rs` - Morton4 property tests
- `src/concurrency/tc_mvcc_tests.rs` - TC-MVCC LinCheck tests
- `tests/integration_phase_a.rs` - End-to-end integration tests

### Benchmark Files

- `benches/teb_throughput.rs` - TEB append/replay benchmarks
- `benches/st_octree_query.rs` - ST-Octree query latency
- `benches/morton4_encoding.rs` - Morton4 encode/decode speed

### Documentation

- `docs/04D-Spacetime-Storage-Architecture.md` - TEB and ST-Octree design
- `docs/05-TC-MVCC-Specification.md` - TC-MVCC semantics
- `docs/06-Branch-Management.md` - Branch operations guide

## Tasks

### 1.0 Temporal Edge Buffer (TEB) Implementation
- [ ] 1.1 Define TEBRecord structure with CBOR serialization
- [ ] 1.2 Implement TEB append operation with atomic offset allocation
- [ ] 1.3 Implement WAL group commit with configurable flush interval
- [ ] 1.4 Add fsync after flush for durability
- [ ] 1.5 Create segmented memory-mapped file storage (64MB segments)
- [ ] 1.6 Build (branch, t) → segment_offset index using B+tree
- [ ] 1.7 Implement replay(branch, t0, t1) iterator
- [ ] 1.8 Implement materialize(branch, at_t) checkpoint builder
- [ ] 1.9 Add segment compaction for obsolete records
- [ ] 1.10 Write unit tests for append/replay correctness
- [ ] 1.11 Write property tests for replay determinism
- [ ] 1.12 Benchmark: verify <100μs p99 append latency
- [ ] 1.13 Benchmark: verify ≥1M records/sec replay speed
- [ ] 1.14 Integration test: TEB + recovery from crash

### 2.0 4D Morton Encoding
- [ ] 2.1 Implement morton4_encode(x, y, z, t, resolution) → i128
- [ ] 2.2 Implement morton4_decode(code: i128) → (u32, u32, u32, u32)
- [ ] 2.3 Use bit interleaving for 4 dimensions (32 bits each)
- [ ] 2.4 Verify Z-order curve properties (locality preservation)
- [ ] 2.5 Write property tests: encode/decode round-trip
- [ ] 2.6 Write property tests: spatial locality (nearby points → nearby codes)
- [ ] 2.7 Write property tests: temporal locality
- [ ] 2.8 Benchmark: encode/decode latency (<10ns target)
- [ ] 2.9 Consider SIMD optimization if needed
- [ ] 2.10 Add Kani proof for overflow safety

### 3.0 ST-Octree (4D Spatial-Temporal Index)
- [ ] 3.1 Define STBounds struct for 4D bounding boxes
- [ ] 3.2 Define STOctreeNode with 16 children (2^4)
- [ ] 3.3 Implement insert(node: NodePoint) with auto-subdivision
- [ ] 3.4 Use morton4 codes for ordering within leaves
- [ ] 3.5 Implement query_box(bounds: STBounds) with octant pruning
- [ ] 3.6 Implement query_sphere(center, radius_xyz, radius_t)
- [ ] 3.7 Add read-copy-update for concurrent inserts
- [ ] 3.8 Use memory-mapped file for octree storage
- [ ] 3.9 Implement lazy loading of subtrees
- [ ] 3.10 Create morton_code → mmap_offset index
- [ ] 3.11 Write unit tests for insert/query correctness
- [ ] 3.12 Write property tests: no false negatives in queries
- [ ] 3.13 Benchmark: verify ≥80% pruning on uniform 4D data
- [ ] 3.14 Benchmark: insertion latency (<50μs p99)
- [ ] 3.15 Stress test: 10M points without OOM

### 4.0 TC-MVCC (Temporal-Causal MVCC)
- [ ] 4.1 Define Version struct: (epoch, branch, verno, vc?)
- [ ] 4.2 Implement is_visible(version, read_epoch, read_branch)
- [ ] 4.3 Maintain branch ancestry graph for is_ancestor checks
- [ ] 4.4 Cache ancestry computations for performance
- [ ] 4.5 Implement TCMVCCTransaction::begin(at_t, branch, mode)
- [ ] 4.6 Implement TCMVCCTransaction::commit() with epoch allocation
- [ ] 4.7 Implement TCMVCCTransaction::rollback()
- [ ] 4.8 Implement TCMVCCTransaction::snapshot()
- [ ] 4.9 Use AtomicU64 for epoch allocation (monotonicity)
- [ ] 4.10 Publish epoch only after commit completes
- [ ] 4.11 Optionally integrate VectorClock for causal tracking
- [ ] 4.12 Write unit tests for visibility rules
- [ ] 4.13 Write LinCheck tests for concurrent transactions
- [ ] 4.14 Verify zero reader-writer blocking
- [ ] 4.15 Benchmark: visibility check latency (<10ns)

### 5.0 Branch Management Primitives
- [ ] 5.1 Define BranchMetadata struct: (id, parent, created_at, tip_epoch)
- [ ] 5.2 Implement create_branch(parent, name) → BranchId
- [ ] 5.3 Maintain immutable parent relationships
- [ ] 5.4 Track tip_epoch for each branch
- [ ] 5.5 Implement is_ancestor(ancestor, descendant) → bool
- [ ] 5.6 Implement lineage(branch) → Vec<BranchId>
- [ ] 5.7 Cache ancestry computations using LRU cache
- [ ] 5.8 Write unit tests for branch operations
- [ ] 5.9 Write integration tests: create → fork → ancestry queries

### 6.0 Integration & End-to-End Testing
- [ ] 6.1 Integration test: insert nodes → TEB → materialize → verify
- [ ] 6.2 Integration test: insert nodes → ST-Octree → query → verify
- [ ] 6.3 Integration test: TC-MVCC snapshot isolation across branches
- [ ] 6.4 Integration test: concurrent writers with branch isolation
- [ ] 6.5 Integration test: crash recovery from TEB replay
- [ ] 6.6 Integration test: ST-Octree with 1M points (memory, perf)
- [ ] 6.7 Verify all invariants maintained (Kani proofs where applicable)
- [ ] 6.8 Verify zero quality standard violations (no TODO, unimplemented!, etc.)

### 7.0 Performance Benchmarking
- [ ] 7.1 TEB append throughput benchmark (target: ≥10K ops/sec)
- [ ] 7.2 TEB replay speed benchmark (target: ≥1M records/sec)
- [ ] 7.3 morton4 encode/decode benchmark (target: <10ns)
- [ ] 7.4 ST-Octree insertion benchmark (target: <50μs p99)
- [ ] 7.5 ST-Octree query benchmark (target: <1ms p99)
- [ ] 7.6 ST-Octree pruning ratio benchmark (target: ≥80%)
- [ ] 7.7 TC-MVCC visibility check benchmark (target: <10ns)
- [ ] 7.8 Snapshot materialization benchmark (target: <2s for 1M nodes)
- [ ] 7.9 Generate performance report comparing to targets

### 8.0 Documentation
- [ ] 8.1 Write TEB design document with examples
- [ ] 8.2 Write ST-Octree API documentation
- [ ] 8.3 Write morton4 encoding specification
- [ ] 8.4 Write TC-MVCC semantics guide
- [ ] 8.5 Write branch management operations guide
- [ ] 8.6 Add inline API documentation (rustdoc)
- [ ] 8.7 Create Phase A completion report with metrics

## Notes

### Testing Strategy
- **Unit tests**: Test each component in isolation
- **Property tests**: Verify algorithmic properties (round-trip, locality, determinism)
- **LinCheck tests**: Verify TC-MVCC concurrent safety
- **Integration tests**: Test components working together
- **Benchmarks**: Establish performance baselines

### Performance Targets (Phase A)
- TEB append: <100μs p99
- TEB replay: ≥1M records/sec
- morton4 encode/decode: <10ns
- ST-Octree insert: <50μs p99
- ST-Octree query: <1ms p99
- ST-Octree pruning: ≥80%
- TC-MVCC visibility: <10ns
- Snapshot materialize: <2s for 1M nodes

### Quality Standards
- Zero `unimplemented!()` macros
- Zero `todo!()` macros
- Zero TODO/FIXME comments in code
- All functions have documentation
- All public APIs have examples
- 100% test pass rate
- Compiler warnings addressed

### Dependencies
- `serde_cbor` for TEB payload serialization
- `memmap2` for memory-mapped files (already in use)
- `crossbeam` for concurrent data structures (already in use)
- Optional: `nalgebra` for vector/matrix ops (if Kalman filter needed later)

### Development Order Recommendation
1. **Week 1, Days 1-2**: morton4 encoding (foundation)
2. **Week 1, Days 3-5**: TEB implementation (storage layer)
3. **Week 1-2 overlap**: ST-Octree (can start after morton4)
4. **Week 2, Days 1-3**: TC-MVCC (builds on existing epoch system)
5. **Week 2, Days 4-5**: Branch management, integration, testing

### Risks & Mitigations
- **Risk**: morton4 performance insufficient
  - **Mitigation**: SIMD optimization, bit manipulation tricks
- **Risk**: ST-Octree memory usage too high
  - **Mitigation**: Memory-mapped files, lazy loading
- **Risk**: TEB write amplification
  - **Mitigation**: Group commits, async fsync
- **Risk**: TC-MVCC complexity delays other phases
  - **Mitigation**: Start simple (no vector clocks initially), add later

---

**Document Created**: 2025-11-06
**Phase**: A (Infrastructure)
**Estimated Effort**: 2 weeks
**Status**: Ready for Implementation
