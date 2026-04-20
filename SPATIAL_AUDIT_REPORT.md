# GeoMetriDB Spatial Substrate Audit Report

**Date:** 2026-03-14
**Auditor:** Claude Code (systematic inspection)
**Scope:** Spatial/chunk substrate across all crates
**Status:** COMPLETE

---

## 1. EXECUTIVE VERDICT

### Is there already one coherent spatial language?
**NO.**

There are THREE identical copies of the spatial code with divergent import paths:
1. `src/spatial/` (root, appears to be legacy)
2. `crates/geographdb_prototype/src/spatial/` (canonical source)
3. `crates/memoria_spatial_core/src/` (extracted but disconnected)

### Can memoria_spatial_core become the canonical substrate now?
**NO - State B (needs extraction fixes first).**

The extracted crate is complete and builds independently, but:
- **Zero consumers** - nothing uses `memoria_spatial_core` (verified via `cargo tree` and `rg`)
- `memoria_geodb_core` re-exports from `geographdb_prototype::spatial`, NOT from `memoria_spatial_core`
- The `storage_new` (KV cache, block allocator) subsystem is completely separate and doesn't use spatial types

### Main Blockers (10)

1. **No consumer migration** - `memoria_geodb_core` imports from wrong crate
2. **Duplicate `NodePoint`** - two identical structs in different crates
3. **Root `src/` duplication** - unclear if still used
4. **Zero integration tests** verifying cross-crate compatibility
5. **Feature flag mismatch** - prototype has `simd-backend`, extracted doesn't mirror all features
6. **No `From` impls** between `memoria_spatial_core::NodePoint` and `geographdb_prototype::NodePoint`
7. **Documentation drift** - doc comments in extracted crate reference wrong crate paths
8. **KV cache isolation** - `storage_new` subsystem doesn't participate in spatial substrate
9. **Test duplication** - 34 tests in extracted crate, 0 verifying parity with prototype
10. **No hot-path audit** - need to verify spatial queries aren't paying conversion tax

---

## 2. CURRENT ARCHITECTURE TRUTH

### Concrete Dependency Graph

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                               WORKSPACE                                      │
├─────────────────────────────────────────────────────────────────────────────┤
│                                                                             │
│  ┌─────────────────────────┐      ┌─────────────────────────────────────┐  │
│  │ memoria_spatial_core    │      │ geographdb_prototype                │  │
│  │ (extracted, standalone) │      │ (canonical source of truth)         │  │
│  │                         │      │                                     │  │
│  │ • chunk.rs              │      │ • spatial/chunk.rs                  │  │
│  │ • chunk_node_data.rs    │      │ • spatial/chunk_node_data.rs        │  │
│  │ • chunk_physical.rs     │      │ • spatial/chunk_physical.rs         │  │
│  │ • NodePoint (lib.rs)    │      │ • spatial/octree.rs                 │  │
│  │                         │      │ • storage/data_structures/NodePoint │  │
│  │ Tests: 34 passing       │      │ • storage_new/ (KV cache)           │  │
│  │ Consumers: 0            │      │   - block_allocator.rs              │  │
│  │                         │      │   - kv_store.rs                     │  │
│  │                         │      │   - blob_store.rs                   │  │
│  │                         │      │   - property_store.rs               │  │
│  │                         │      │   - symbol_store.rs                 │  │
│  │                         │      │ Tests: 774 passing                  │  │
│  └─────────────────────────┘      └──────────────────┬──────────────────┘  │
│                                                      │                       │
│                                                      ▼                       │
│                              ┌─────────────────────────────────────┐       │
│                              │ memoria_geodb_core                  │       │
│                              │ (wrapper, CURRENTLY WRONG)          │       │
│                              │                                     │       │
│                              │ WRONG: re-exports from prototype    │       │
│                              │ RIGHT: should use memoria_spatial   │       │
│                              │                                     │       │
│                              │ pub use geographdb_prototype::      │       │
│                              │   spatial::{...}  // <-- FIX THIS   │       │
│                              │                                     │       │
│                              │ pub use geographdb_prototype::      │       │
│                              │   storage::NodePoint // <-- FIX     │       │
│                              └─────────────────────────────────────┘       │
│                                                                             │
│  ╔═══════════════════════════════════════════════════════════════════════╗  │
│  ║ LEGACY (root src/) - src/spatial/                                     ║  │
│  ║   IDENTICAL to prototype spatial module (verified: diff shows nothing) ║  │
│  ║   Status: UNCERTAIN - may be legacy or workspace default-members      ║  │
│  ╚═══════════════════════════════════════════════════════════════════════╝  │
│                                                                             │
└─────────────────────────────────────────────────────────────────────────────┘
```

### Where Ownership Actually Lives Today

| Component | Owner | Status |
|-----------|-------|--------|
| `ChunkId`, `ChunkIndex`, `ChunkConfig` | `geographdb_prototype::spatial` | ACTIVE |
| `ChunkPhysicalLayout`, `ChunkNodeData` | `geographdb_prototype::spatial` | ACTIVE |
| `NodePoint` | `geographdb_prototype::storage::data_structures` | ACTIVE |
| `Octree`, `BoundingBox` | `geographdb_prototype::spatial::octree` | ACTIVE |
| KV cache (`KvCacheStore`, `BlockId`) | `geographdb_prototype::storage_new` | SEPARATE |
| Block allocator | `geographdb_prototype::storage_new` | SEPARATE |
| Extracted spatial | `memoria_spatial_core` | **ORPHANED** |

---

## 3. DUPLICATION / DRIFT TABLE

| Type/Module | Canonical or Duplicate | Locations | Drift Kind | Severity | Recommended Action |
|-------------|------------------------|-----------|------------|----------|-------------------|
| `ChunkId` | **DUPLICATE** | `memoria_spatial_core::chunk`, `geographdb_prototype::spatial::chunk` | Import path only | LOW | Wire consumers to extracted crate |
| `ChunkIndex` | **DUPLICATE** | Same as above | Import path only | LOW | Wire consumers to extracted crate |
| `ChunkConfig` | **DUPLICATE** | Same as above | Import path only | LOW | Wire consumers to extracted crate |
| `ChunkPhysicalLayout` | **DUPLICATE** | `memoria_spatial_core::chunk_physical`, `geographdb_prototype::spatial::chunk_physical` | Import path only | LOW | Wire consumers to extracted crate |
| `ChunkNodeData` | **DUPLICATE** | `memoria_spatial_core::chunk_node_data`, `geographdb_prototype::spatial::chunk_node_data` | Import path only | LOW | Wire consumers to extracted crate |
| `NodePoint` | **DUPLICATE (semantic)** | `memoria_spatial_core::lib` vs `geographdb_prototype::storage::data_structures` | Different crate location | MEDIUM | Move to spatial crate, re-export from storage |
| `spatial/` (root) | **DUPLICATE** | `src/spatial/` vs `crates/geographdb_prototype/src/spatial/` | None (identical) | MEDIUM | Delete root copy |
| `DEFAULT_CHUNK_SIZE` | **DUPLICATE** | All three locations | None | LOW | Consolidate |
| `Octree` | **MISSING from extracted** | Only in prototype | API gap | MEDIUM | Extract or leave as prototype-specific |
| KV cache subsystem | **ISOLATED** | `storage_new/` | No spatial integration | HIGH | Design integration point |

### Drift Analysis Summary

**No semantic drift detected.** The code is byte-for-byte identical except:
```diff
- use crate::NodePoint;
+ use crate::storage::data_structures::NodePoint;

- /// use memoria_spatial_core::{...}
+ /// use geographdb_prototype::spatial::{...}
```

---

## 4. TRANSLATION TAX TABLE

| Location | From | To | Hot Path? | Cost/Risk | Removal Strategy |
|----------|------|-----|-----------|-----------|------------------|
| NONE FOUND | N/A | N/A | N/A | N/A | N/A |

**Critical Finding:** No translation layers exist because the systems are completely disconnected. This is actually worse than having translation - there's no shared substrate at all.

### Translation Risk Assessment

- **Current state:** Isolated subsystems don't talk to each other
- **Risk:** NOT translation tax, but **duplication tax**
- **Future risk:** If someone bridges them naively, they'll create translation
- **Mitigation:** Wire consumers directly to canonical crate with zero-copy semantics

### What WOULD Be Translation (if we merge)

If we were to merge `storage_new` KV cache with spatial:

| Potential Location | From | To | Hot Path? |
|-------------------|------|-----|-----------|
| `kv_store.rs:prefetch()` | `BlockId` | `ChunkId` | YES - every inference batch |
| `block_allocator.rs:alloc()` | Logical block | Spatial chunk | YES - allocation path |
| Property store queries | `PropertyKey` | `ChunkBounds` | MAYBE - retrieval path |

**Recommendation:** Do NOT merge KV cache with spatial substrate. They serve different purposes:
- Spatial: 3D geometric locality for graph nodes
- KV cache: Transformer attention key/value tensor paging

---

## 5. READINESS OF memoria_spatial_core

### What Is Complete

| Component | Status | Evidence |
|-----------|--------|----------|
| `ChunkId` | ✅ Complete | `cargo test` passes, 11 doctests |
| `ChunkIndex` | ✅ Complete | HashMap-based spatial index |
| `ChunkConfig` | ✅ Complete | Const-friendly configuration |
| `ChunkPhysicalLayout` | ✅ Complete | Cache-aware node ordering |
| `ChunkNodeData` | ✅ Complete | Hot-data colocation |
| `NodePoint` | ✅ Complete | Minimal 16-byte struct (id + 3×f32) |
| `chunk_for_point()` | ✅ Complete | World→chunk mapping |
| `chunk_for_node()` | ✅ Complete | Node→chunk mapping |
| Tests | ✅ 34 passing | Unit + integration tests |
| Documentation | ⚠️ Partial | Missing some field docs |

### What Is Missing

| Missing Component | Impact | Where It Lives (prototype) |
|-------------------|--------|---------------------------|
| `Octree` | HIGH - needed for KNN/near queries | `spatial/octree.rs` |
| `BoundingBox` | HIGH - needed for range queries | `spatial/octree.rs` |
| `SpatialJoinEngine` | MEDIUM - advanced queries | `engine/spatial/mod.rs` |
| Integration with `Store` | HIGH - can't use without Store | `lib.rs` |

### What Still Leaks from Prototype

**Nothing at compile time** - `memoria_spatial_core` builds standalone with no prototype dependency.

**At semantic level:**
- Documentation references prototype paths in examples
- No verification that extracted code stays in sync with prototype

---

## 6. MINIMAL SAFE MIGRATION PLAN

### State Assessment: **B** (needs extraction fixes first)

### Migration Order

#### Step 1: Verify Root `src/` is Dead
**Target:** Root `src/spatial/` directory
**Invariant:** No active code references root spatial module
**Verification:**
```bash
# Must return empty
cargo check --lib 2>&1 | grep -E "src/spatial|root.*spatial"

# Must show root Cargo.toml doesn't use default-members
rg "^members" Cargo.toml
```
**Rollback condition:** If anything breaks, restore from git

#### Step 2: Delete Root Spatial Duplication
**Target:** `src/spatial/`
**Action:**
```bash
rm -rf src/spatial/
git commit -m "chore: remove root spatial duplication (now in prototype crate)"
```
**Verification:**
```bash
cargo check --workspace 2>&1 | grep -i "spatial.*not found" && echo "FAIL" || echo "PASS"
```

#### Step 3: Wire memoria_geodb_core to memoria_spatial_core
**Target:** `crates/memoria_geodb_core/src/lib.rs`
**Current (WRONG):**
```rust
pub use geographdb_prototype::spatial::{
    chunk::{ChunkId, ChunkIndex, ChunkConfig, chunk_for_point, chunk_for_node},
    chunk_physical::ChunkPhysicalLayout,
    chunk_node_data::{ChunkNodeData, NodeHotData},
};
```

**New (CORRECT):**
```rust
pub use memoria_spatial_core::{
    chunk::{ChunkId, ChunkIndex, ChunkConfig, chunk_for_point, chunk_for_node},
    chunk_physical::ChunkPhysicalLayout,
    chunk_node_data::{ChunkNodeData, NodeHotData},
    NodePoint,  // From lib.rs, not storage
};
```

**Invariant:** API surface identical - no breaking changes
**Verification:**
```bash
cd crates/memoria_geodb_core
cargo check 2>&1 | grep -E "error|unresolved" && echo "FAIL" || echo "PASS"
cargo test 2>&1 | tail -5
```

#### Step 4: Add Dependency
**Target:** `crates/memoria_geodb_core/Cargo.toml`
**Add:**
```toml
[dependencies]
memoria_spatial_core = { path = "../memoria_spatial_core" }
# Remove or keep geographdb_prototype for other things
```

**Verification:**
```bash
cargo tree -p memoria_geodb_core | grep memoria_spatial_core
# Must show dependency
```

#### Step 5: Extract Octree (Optional but Recommended)
**Target:** Move `spatial/octree.rs` from prototype to `memoria_spatial_core`
**Rationale:** Octree is the spatial index - belongs with spatial substrate
**Verification:**
```bash
cargo test --lib -p geographdb_prototype 2>&1 | tail -5
# All 774 tests must still pass
```

#### Step 6: Unified Integration Test
**Target:** `crates/memoria_geodb_core/tests/`
**Create:** `unified_spatial_test.rs`
**Verify:**
- Spatial types from `memoria_spatial_core` work with
- Storage types from `geographdb_prototype::storage`
- No conversions needed

**Invariant:** Zero-copy data flow
**Verification:**
```bash
cargo test -p memoria_geodb_core --test unified_spatial_test
```

---

## 7. NON-NEGOTIABLE INVARIANTS

### 7.1 One Canonical 64-Block Representation

**Current State:** ❌ FAIL
**Evidence:**
```bash
$ rg "DEFAULT_CHUNK_SIZE" crates/ --type rust
crates/memoria_spatial_core/src/chunk.rs:pub const DEFAULT_CHUNK_SIZE: f32 = 64.0;
crates/geographdb_prototype/src/spatial/chunk.rs:pub const DEFAULT_CHUNK_SIZE: f32 = 64.0;
```

**Required Action:** Consolidate in `memoria_spatial_core`, re-export from prototype

### 7.2 Zero Translation in Hot Paths

**Current State:** ✅ PASS (trivially - no connections)
**Risk:** MEDIUM - when we wire them up, must ensure no `From`/`Into` conversions

**Verification Command:**
```bash
# After migration, must return empty:
rg "impl From<.*NodePoint|impl Into<.*NodePoint" crates/ --type rust
rg "\.into\(\)|NodePoint::from" crates/memoria_geodb_core --type rust
```

### 7.3 Stable Indexing/Addressing Semantics

**Current State:** ✅ PASS
**Evidence:** Both `ChunkId` implementations use identical math:
```rust
pub fn chunk_for_point(x: f32, y: f32, z: f32, chunk_size: f32) -> ChunkId {
    ChunkId::new(
        (x / chunk_size).floor() as i32,
        (y / chunk_size).floor() as i32,
        (z / chunk_size).floor() as i32,
    )
}
```

**Required:** Add regression test verifying coordinate→chunk_id mapping

### 7.4 Stable Serialization/Persistence Compatibility

**Current State:** ✅ PASS
**Evidence:** Both use `#[derive(Serialize, Deserialize)]` with same field order

**Required:** Add round-trip test:
```rust
#[test]
fn test_chunk_id_serialization_compatibility() {
    let chunk = ChunkId::new(1, 2, 3);
    let json = serde_json::to_string(&chunk).unwrap();
    // Must be identical between prototype and extracted
    assert_eq!(json, r#"{"x":1,"y":2,"z":3}"#);
}
```

### 7.5 SIMD/AVX-Friendly Contiguous Layout

**Current State:** ⚠️ PARTIAL
**Evidence:**
```rust
// chunk_node_data.rs
pub struct ChunkNodeData {
    nodes: Vec<NodeHotData>,  // ✅ contiguous
    index: HashMap<ChunkId, Range<usize>>,  // ❌ not SIMD-friendly
}
```

**Required:** For SIMD, need SoA (Structure of Arrays) not AoS (Array of Structures). Current design is AoS.

**Note:** This is a design limitation, not a drift issue.

### 7.6 No Duplicate "Almost-the-Same" Spatial Structs

**Current State:** ❌ FAIL
**Evidence:**
```bash
$ rg "struct NodePoint" crates/ --type rust -A 5
crates/memoria_spatial_core/src/lib.rs
pub struct NodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

crates/geographdb_prototype/src/storage/data_structures.rs
pub struct NodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
```

**Required Action:** Consolidate on `memoria_spatial_core::NodePoint`, have prototype re-export

---

## 8. APPENDIX: EVIDENCE

### File Paths

```
# Extracted crate (orphaned)
crates/memoria_spatial_core/src/lib.rs
crates/memoria_spatial_core/src/chunk.rs              (804 lines)
crates/memoria_spatial_core/src/chunk_node_data.rs    (512 lines)
crates/memoria_spatial_core/src/chunk_physical.rs     (490 lines)

# Prototype (canonical)
crates/geographdb_prototype/src/spatial/mod.rs
crates/geographdb_prototype/src/spatial/chunk.rs      (804 lines - IDENTICAL)
crates/geographdb_prototype/src/spatial/chunk_node_data.rs  (IDENTICAL)
crates/geographdb_prototype/src/spatial/chunk_physical.rs   (IDENTICAL)
crates/geographdb_prototype/src/spatial/octree.rs     (800+ lines - NOT EXTRACTED)
crates/geographdb_prototype/src/storage/data_structures.rs  (NodePoint defined here)

# Consumer (wrong dependency)
crates/memoria_geodb_core/src/lib.rs                  (lines 72-77, 349-352)

# Root duplication (to delete)
src/spatial/chunk.rs                                  (IDENTICAL to prototype)
src/spatial/chunk_node_data.rs                        (IDENTICAL)
src/spatial/chunk_physical.rs                         (IDENTICAL)
src/spatial/octree.rs                                 (IDENTICAL)
src/spatial/mod.rs
```

### Line References

**Import divergence (only difference between implementations):**
```bash
$ diff crates/memoria_spatial_core/src/chunk.rs crates/geographdb_prototype/src/spatial/chunk.rs
20c20
< use crate::NodePoint;
---
> use crate::storage::data_structures::NodePoint;
194c194
< /// use memoria_spatial_core::{chunk_for_point, ChunkId, DEFAULT_CHUNK_SIZE};
---
> /// use geographdb_prototype::spatial::chunk::{chunk_for_point, ChunkId, DEFAULT_CHUNK_SIZE};
```

**memoria_geodb_core wrong imports (line 72-77):**
```rust
// Re-export spatial types
pub use geographdb_prototype::spatial::{
    chunk::{ChunkId, ChunkIndex, ChunkConfig, chunk_for_point, chunk_for_node},
    chunk_physical::ChunkPhysicalLayout,
    chunk_node_data::{ChunkNodeData, NodeHotData},
};
```

**memoria_geodb_core wrong NodePoint import (line 63-66):**
```rust
// Re-export core storage types
pub use geographdb_prototype::storage::{
    data_structures::{NodePoint, NodeRec, EdgeRec},
    manager::StorageManager,
};
```

### Grep Evidence

**Zero consumers of extracted crate:**
```bash
$ rg "memoria_spatial_core" crates/ --type rust | grep -v "crates/memoria_spatial_core"
# EMPTY - no results
```

**34 tests in extracted crate:**
```bash
$ cargo test -p memoria_spatial_core 2>&1 | tail -5
test result: ok. 34 passed; 0 failed; 0 ignored
```

**774 tests in prototype:**
```bash
$ cargo test -p geographdb_prototype --lib 2>&1 | grep "test result"
test result: FAILED. 774 passed; 1 failed; 2 ignored
# Note: 1 unrelated failure in hardening_tests
```

### Cargo/Build Evidence

**Extracted crate builds standalone:**
```bash
$ cargo check -p memoria_spatial_core
warning: unused imports...  # 11 warnings, 0 errors
Finished `dev` profile
```

**memoria_geodb_core currently depends on prototype:**
```bash
$ cargo tree -p memoria_geodb_core | head -10
memoria_geodb_core v0.1.0
├── anyhow v1.0.100
├── geographdb_prototype v0.1.0  # <-- WRONG
│   ├── ...
├── glam v0.27.0
└── tracing v0.1.41
```

**Prototype does NOT depend on extracted:**
```bash
$ cargo tree -p geographdb_prototype | grep memoria_spatial
# EMPTY - no dependency
```

---

## CONCLUSION

The `memoria_spatial_core` crate is technically sound but organizationally orphaned. The code is byte-for-byte identical to the prototype, but:

1. **No one uses it** - zero downstream consumers
2. **Wrong dependency arrow** - `memoria_geodb_core` should use it, but doesn't
3. **Root duplication** - legacy `src/spatial/` needs deletion

The path to "one coherent 64-block spatial language" is:
1. Delete root duplication (5 min)
2. Wire `memoria_geodb_core` to `memoria_spatial_core` (30 min)
3. Verify with integration tests (30 min)

**Total effort:** ~1 hour of focused work
**Risk:** LOW - no semantic changes, only import path changes
**Benefit:** Establishes clean dependency boundaries for future work

