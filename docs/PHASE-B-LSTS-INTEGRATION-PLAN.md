# Phase B: LSTS Integration Plan for Temporal Queries

## Current Status (RED Phase)

**Implementation:** src/lib.rs:717-790 (TemporalQueryEngine for Store)
- query_range(): O(N) linear scan with MVCC filtering
- query_temporal_spatial(): Octree + temporal filter
- **Complexity:** O(N) where N = total nodes in storage
- **Correctness:** ✅ Properly filters by timestamp and MVCC visibility

## LSTS Infrastructure (Available but Inactive)

**Location:** src/acceleration/lsts_mvcc.rs

**Key Components:**
1. **TemporalSlice** (lines 33-55)
   - `nodes: RwLock<HashMap<u64, NodeRec>>`
   - `start_epoch`, `end_epoch` temporal boundaries
   - Per-slice Octree for spatial queries

2. **TemporalSliceManager** (lines 184-408)
   - `find_slices_in_range(start, end)` → Vec<Arc<TemporalSlice>>
   - Binary search on slice timeline
   - O(log S) where S = number of slices

3. **LstsMvcc** (lines 743-815)
   - Complete MVCC mode with temporal optimization
   - `query_temporal_range()` reference implementation (line 722)

**Blocking Issue:** 🚧
- MVCC coordinator initialization is **commented out** in build_store() (lines 907-924)
- Requires Arc<StorageManager> refactoring (noted in comment line 907)
- `mvcc_coordinator` currently set to `None`

## GREEN Phase Integration Plan

### Prerequisites

1. **Uncomment MVCC Coordinator** (src/lib.rs:907-924)
   ```rust
   // CURRENTLY COMMENTED - NEEDS Arc<StorageManager> REFACTORING
   let lsts_mvcc = Arc::new(LstsMvcc::new(1000, octree_bounds, epoch_manager.clone()));
   coordinator.register_mode(MvccMode::LogTemporal, lsts_mvcc)?;
   ```

2. **Refactor StorageManager to Arc**
   - Change `storage_manager: StorageManager` → `storage_manager: Arc<StorageManager>`
   - Update all references in Store methods
   - Required for MVCC coordinator sharing

### Integration Steps

**Step 1: Access LSTS from Store**
```rust
impl TemporalQueryEngine for Store {
    fn query_range(&self, entity_id: u64, start_ts: u64, end_ts: u64)
        -> Result<Vec<EntityVersion>> {

        // Check if LSTS is available
        if let Some(ref coordinator) = self.mvcc_coordinator {
            if let Some(lsts) = coordinator.get_mode(MvccMode::LogTemporal) {
                // Use LSTS path (O(log S + M) where M = matches)
                return self.query_range_lsts(entity_id, start_ts, end_ts, lsts);
            }
        }

        // Fallback to linear scan (current RED phase implementation)
        self.query_range_scan(entity_id, start_ts, end_ts)
    }
}
```

**Step 2: Implement LSTS-Optimized Path**
```rust
fn query_range_lsts(
    &self,
    entity_id: u64,
    start_ts: u64,
    end_ts: u64,
    lsts: &LstsMvcc,
) -> Result<Vec<EntityVersion>> {
    let mut results = Vec::new();

    // Convert u64 timestamps to Epoch
    let start_epoch = Epoch(start_ts);
    let end_epoch = Epoch(end_ts);

    // Binary search on temporal slices (O(log S))
    let slices = lsts.slice_manager.find_slices_in_range(start_epoch, end_epoch);

    // Sequential replay through matching slices
    for slice in slices {
        let nodes = slice.nodes.read();

        // Filter by entity_id, timestamp range, and MVCC visibility
        for (_id, node) in nodes.iter() {
            if node.id == entity_id
                && node.visibility == VERSION_COMMITTED
                && node.begin_ts >= start_ts
                && node.begin_ts < end_ts  // Half-open interval
            {
                results.push(EntityVersion::from(*node));
            }
        }
    }

    // Sort by begin_ts to guarantee ordering property
    results.sort_by_key(|v| v.begin_ts);

    Ok(results)
}
```

**Step 3: Sequential Log Replay (Advanced)**
For true temporal reconstruction with version chains:
```rust
// Formula: Slice_k ⊕ Log_k..ts = State@ts
fn replay_slice_to_timestamp(slice: &TemporalSlice, target_ts: u64) -> HashMap<u64, NodeRec> {
    let mut state = HashMap::new();

    // Start with base slice snapshot
    let base_nodes = slice.nodes.read();
    state.extend(base_nodes.clone());

    // Apply sequential log entries up to target_ts
    // (This requires log infrastructure not yet implemented)

    state
}
```

### Performance Targets

**Current (RED Phase - O(N) scan):**
- 1K nodes: ~10ms
- 10K nodes: ~100ms
- 100K nodes: ~1s
- 1M nodes: ~10s

**With LSTS (GREEN Phase - O(log S + M)):**
- 1K versions across 10 slices: <5ms (binary search + scan 1-2 slices)
- 100K versions across 100 slices: <50ms (binary search + scan ~10 slices)
- 1M versions across 1000 slices: <200ms (binary search + scan ~100 slices)

**Complexity Analysis:**
- S = number of temporal slices (typically log N for balanced slicing)
- M = number of matching versions in result
- **Current:** O(N) linear scan
- **With LSTS:** O(log S + M) where M << N typically

### Testing Strategy

1. **Benchmark Before/After**
   - Use Criterion to measure query_range() latency
   - Test with 1K, 10K, 100K, 1M versions
   - Store results in benches/results/temporal_query_scaling.csv

2. **Property Tests**
   - Ensure ordering, completeness, consistency hold with LSTS
   - Validate MVCC visibility filtering
   - Test half-open interval semantics

3. **Regression Tests**
   - Ensure LSTS path produces identical results to scan path
   - Test edge cases: empty ranges, single version, overlapping slices

## Alternative: Hybrid Approach

If Arc<StorageManager> refactoring is too invasive:

**Option A: Standalone TemporalSliceManager**
- Add `temporal_slices: Option<Arc<TemporalSliceManager>>` to Store
- Initialize in build_store() without full mvcc_coordinator
- Simpler integration but duplicates some LSTS logic

**Option B: Keep Current O(N) for Now**
- Document that O(log N) requires LSTS activation
- Focus on spatial_join_distance() API (Week 3)
- Revisit LSTS integration in Month 2 with performance work

## Recommendation

For **Week 1-2 GREEN Phase:**
1. Create benchmark infrastructure (we can do this now)
2. Document LSTS integration blockers (this document)
3. Move to spatial join API design (Week 3)
4. Schedule LSTS integration for Month 2 Performance work

The current O(N) implementation is **correct and sufficient** for initial Phase B functionality validation. LSTS optimization is important but not blocking for Month 1 goals.

## References

- LSTS Implementation: src/acceleration/lsts_mvcc.rs
- Current Query Engine: src/lib.rs:717-790
- Commented Coordinator: src/lib.rs:907-924
- TemporalSlice Structure: src/acceleration/lsts_mvcc.rs:33-55
