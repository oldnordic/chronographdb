# Arc<StorageManager> Refactor Plan
**Phase B Month 2 Week 5 - LSTS Integration Prerequisite**

## Document Status
- **Version**: 1.0 (2025-11-08)
- **Phase**: B Month 2 (Performance)
- **Status**: 🔄 In Progress (Session 1 of ~3)

---

## 1. Motivation

### 1.1 Current Blocker

**LSTS Integration Blocked:**
```rust
// src/lib.rs:904-924 (currently commented out)
pub struct Store {
    storage_manager: StorageManager,  // ❌ Owned, prevents sharing
    // mvcc_coordinator: Option<Arc<MvccCoordinator>>,  // ⚠️ COMMENTED OUT
}
```

**Why This Blocks LSTS:**
- `MvccCoordinator` requires `Arc<StorageManager>` for shared ownership
- Multiple MVCC components need concurrent read access
- LSTS temporal slicing needs independent access to storage layer

### 1.2 Target Architecture

```rust
pub struct Store {
    storage_manager: Arc<StorageManager>,  // ✅ Shared ownership
    mvcc_coordinator: Option<Arc<MvccCoordinator>>,  // ✅ Enabled
}
```

**Benefits:**
- ✅ Enables LSTS O(log N) temporal queries
- ✅ Allows multiple MVCC components to share storage access
- ✅ Prepares for future distributed/multi-threaded query execution
- ✅ Matches Rust idioms for shared infrastructure

---

## 2. Refactor Scope

### 2.1 Files Requiring Changes

**Core Changes (Critical Path):**
1. `src/lib.rs` - Store structure + all methods
2. `src/storage/manager.rs` - May need interior mutability
3. `src/acceleration/mvcc_coordinator.rs` - Uncomment integration

**Secondary Changes (Method Signatures):**
4. `src/storage/node_store.rs` - Methods taking `&StorageManager`
5. `src/storage/edge_store.rs` - Methods taking `&StorageManager`
6. `src/concurrency/*.rs` - MVCC components referencing storage

**Test/Build Changes:**
7. `build_store()` function (src/lib.rs)
8. All integration tests
9. All benchmarks

### 2.2 Affected Methods Count

**Estimated changes:**
- Store methods: ~30-40 methods (all using `&self.storage_manager`)
- NodeStore/EdgeStore: ~10 methods (signature changes)
- MVCC components: ~5-10 methods
- Tests: ~20 test functions

**Total LOC impact:** ~500-800 lines (mostly mechanical changes)

---

## 3. Implementation Strategy

### Phase 1: Core Structural Changes (Session 1)

**Step 1: Update Store Structure**
```rust
// Before
pub struct Store {
    storage_manager: StorageManager,
    octree: Octree,
    mvcc_coordinator: Option<Arc<MvccCoordinator>>,  // Commented out
}

// After
use std::sync::Arc;

pub struct Store {
    storage_manager: Arc<StorageManager>,
    octree: Octree,
    mvcc_coordinator: Option<Arc<MvccCoordinator>>,  // Enabled!
}
```

**Step 2: Update build_store() Constructor**
```rust
// Before
pub fn build_store() -> Result<Store> {
    let storage_manager = StorageManager::open(&base_path)?;
    Ok(Store {
        storage_manager,
        // ...
    })
}

// After
pub fn build_store() -> Result<Store> {
    let storage_manager = Arc::new(StorageManager::open(&base_path)?);
    Ok(Store {
        storage_manager,
        // ...
    })
}
```

**Step 3: Update All Store Methods**
```rust
// Before (examples)
impl Store {
    pub fn write_node_raw(&mut self, node: &NodeRec) -> Result<()> {
        self.storage_manager.write_node(node)
    }

    pub fn node_at(&self, idx: u64) -> NodeRec {
        self.storage_manager.get_node_record(idx).unwrap()
    }
}

// After (Arc deref is automatic, minimal changes needed)
impl Store {
    pub fn write_node_raw(&mut self, node: &NodeRec) -> Result<()> {
        self.storage_manager.write_node(node)  // Arc<T> derefs to &T
    }

    pub fn node_at(&self, idx: u64) -> NodeRec {
        self.storage_manager.get_node_record(idx).unwrap()  // Still works!
    }
}
```

**Compilation Check:**
```bash
cargo check 2>&1 | tee /tmp/arc_refactor_errors.txt
```

### Phase 2: Interior Mutability (Session 2)

**Challenge:** StorageManager has mutable methods (`write_node`, `append`, etc.)

**Solution Options:**

**Option A: RwLock for Shared Mutability**
```rust
use parking_lot::RwLock;

pub struct StorageManager {
    node_store: RwLock<NodeStore>,
    edge_store: RwLock<EdgeStore>,
    // ... other fields
}

impl StorageManager {
    pub fn write_node(&self, node: &NodeRec) -> Result<()> {
        let mut node_store = self.node_store.write();
        node_store.append(self, node)
    }
}
```

**Option B: Keep Existing &mut Self Pattern**
```rust
// Store methods that need mutation take Arc<StorageManager>
// and temporarily get mutable access

impl Store {
    pub fn write_node_raw(&mut self, node: &NodeRec) -> Result<()> {
        // This will require careful handling
        // May need Mutex or explicit synchronization
    }
}
```

**Decision:** Start with **Option A (RwLock)** for cleaner semantics.

### Phase 3: LSTS Integration (Session 3)

**Step 1: Uncomment mvcc_coordinator**
```rust
pub struct Store {
    storage_manager: Arc<StorageManager>,
    mvcc_coordinator: Option<Arc<MvccCoordinator>>,  // ✅ Enabled
}

impl Store {
    pub fn new(...) -> Result<Self> {
        let coordinator = Arc::new(MvccCoordinator::new(
            storage_manager.clone(),  // ✅ Now possible!
            // ... other args
        ));

        Ok(Store {
            storage_manager,
            mvcc_coordinator: Some(coordinator),
            // ...
        })
    }
}
```

**Step 2: Implement O(log N) query_range()**
```rust
impl TemporalQueryEngine for Store {
    fn query_range(&self, node_id: u64, start_ts: u64, end_ts: u64)
        -> Result<Vec<EntityVersion>>
    {
        if let Some(ref coordinator) = self.mvcc_coordinator {
            // Use LSTS binary search (O(log N))
            coordinator.lsts_query_range(node_id, start_ts, end_ts)
        } else {
            // Fallback to naive scan (O(N))
            self.naive_query_range(node_id, start_ts, end_ts)
        }
    }
}
```

**Step 3: Benchmark and Validate**
```bash
cargo bench --bench temporal_query_scaling
```

**Expected Results:**
- 100 versions: 445µs → ~100µs (4x speedup)
- 10K versions: 42ms → 5-10ms (4-8x speedup)

---

## 4. Risk Analysis

### 4.1 Compilation Risks

**Risk:** Widespread compilation errors due to ownership changes
**Mitigation:** Incremental refactor with frequent `cargo check`

**Risk:** Lifetime issues with Arc references
**Mitigation:** Arc simplifies lifetimes (no borrow checker issues)

### 4.2 Performance Risks

**Risk:** Arc overhead (atomic reference counting)
**Mitigation:**
- Arc clone is cheap (~10ns)
- No performance-critical hot loops affected
- Benchmark after refactor to validate

**Risk:** RwLock contention on StorageManager
**Mitigation:**
- Readers don't block readers (only writers block)
- Most operations are reads (MVCC snapshot isolation)
- Can optimize with per-component locks if needed

### 4.3 Correctness Risks

**Risk:** Race conditions introduced by shared mutability
**Mitigation:**
- RwLock provides synchronization
- Existing MVCC epoch-based isolation prevents conflicts
- Property tests will catch regressions

---

## 5. Testing Strategy

### 5.1 Compilation Validation
```bash
# After each phase, ensure clean compilation
cargo check
cargo build --release
```

### 5.2 Unit Test Validation
```bash
# Run all existing tests to ensure no regressions
cargo test
```

### 5.3 Integration Test Validation
```bash
# Run property tests (most sensitive to correctness issues)
cargo test --test scrdt_convergence_properties
cargo test --test temporal_query_basic
cargo test --test spatial_join_properties -- --test-threads=1
```

### 5.4 Benchmark Validation
```bash
# Ensure no performance regressions before LSTS integration
cargo bench --bench mvcc_performance
cargo bench --bench temporal_query_scaling
cargo bench --bench spatial_join_scaling
```

**Acceptance Criteria:**
- ✅ All tests pass
- ✅ No significant performance regression (< 10% slowdown acceptable)
- ✅ LSTS integration compiles and runs

---

## 6. Rollback Plan

**If refactor introduces critical issues:**

**Option 1: Revert Commit**
```bash
git revert <commit-hash>
git push
```

**Option 2: Feature Flag**
```toml
# Cargo.toml
[features]
arc-storage = []  # Enable Arc<StorageManager> path

default = []  # Keep old path as default until validated
```

```rust
#[cfg(feature = "arc-storage")]
pub struct Store {
    storage_manager: Arc<StorageManager>,
}

#[cfg(not(feature = "arc-storage"))]
pub struct Store {
    storage_manager: StorageManager,
}
```

**Option 3: Separate Branch**
- Keep `development` stable
- Create `feat/arc-storage-manager` branch
- Merge only after full validation

---

## 7. Session Breakdown

### Session 1 (Current): Core Structural Changes ✅
- [x] Create refactor plan document
- [ ] Change Store.storage_manager to Arc<StorageManager>
- [ ] Update build_store() to Arc::new(...)
- [ ] Fix immediate compilation errors
- [ ] Test basic compilation

**Time Estimate:** 1-2 hours

### Session 2: Interior Mutability + Full Compilation
- [ ] Add RwLock to StorageManager fields
- [ ] Update all mutable methods to use interior mutability
- [ ] Fix all compilation errors
- [ ] Run unit tests
- [ ] Benchmark for regressions

**Time Estimate:** 2-3 hours

### Session 3: LSTS Integration + Validation
- [ ] Uncomment mvcc_coordinator
- [ ] Integrate LSTS temporal slicing
- [ ] Implement O(log N) query_range()
- [ ] Run benchmarks and validate 4-10x speedup
- [ ] Update documentation

**Time Estimate:** 2-3 hours

**Total Estimated Time:** 5-8 hours across 3 sessions

---

## 8. Success Metrics

**Phase 1 Complete:**
- ✅ `cargo check` passes
- ✅ Basic Store construction works
- ✅ No test regressions

**Phase 2 Complete:**
- ✅ `cargo build --release` passes
- ✅ All unit tests pass
- ✅ No performance regression (< 10% slowdown)

**Phase 3 Complete:**
- ✅ LSTS integrated successfully
- ✅ query_range() achieves O(log N) complexity
- ✅ Benchmark shows 4-10x speedup for 10K versions
- ✅ All property tests pass

---

## 9. References

### Related Documents
- `PHASE-B-LSTS-INTEGRATION-PLAN.md` - Original LSTS design
- `TEMPORAL-QUERY-BASELINE-AND-LSTS-BLOCKER.md` - Blocker analysis
- `docs/03-Storage-Engine-Architecture.md` - Storage layer design

### Code Locations
- Store struct: `src/lib.rs:32-41`
- StorageManager: `src/storage/manager.rs:522-900`
- MvccCoordinator: `src/acceleration/mvcc_coordinator.rs:291-400`
- LSTS implementation: `src/acceleration/lsts_mvcc.rs:1-750`

---

## 10. Changelog

| Version | Date       | Changes                                                   |
|---------|------------|-----------------------------------------------------------|
| 1.0     | 2025-11-08 | Initial refactor plan for Arc<StorageManager>            |
|         |            | - Session breakdown defined                              |
|         |            | - Risk analysis complete                                 |
|         |            | - Testing strategy established                           |

---

**Document Authors**: GeoGraphDB Development Team
**Review Status**: 🔄 In Progress (Session 1 of 3)
**Next Review**: After Session 2 interior mutability changes
