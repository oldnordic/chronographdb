# Spatial Consumer Audit Report

**Date:** 2026-03-14
**Task:** Audit and harden spatial substrate consumers to prevent drift

---

## 1. EXECUTIVE VERDICT

| Question | Answer |
|----------|--------|
| Are all meaningful spatial consumers using canonical substrate cleanly? | **YES** |
| Any remaining drift risks? | **MINIMAL** - Only naming collision between storage-format `OctreeNode` and runtime `OctreeNode` |
| Main blockers | None |

All real spatial consumers now use canonical types directly. The only remaining concern is a naming collision between storage-format `OctreeNode` (on-disk layout) and runtime `OctreeNode` (octree traversal node). This is documented but could benefit from renaming in future work.

---

## 2. CONSUMER MAP

| Module/File | Consumer Type | Uses Canonical Types Directly? | Drift Risk | Action |
|-------------|---------------|-------------------------------|------------|--------|
| `memoria_geodb_core/src/lib.rs` | Public API | **YES** - Re-exports from `memoria_spatial_core` | None | Verified ✓ |
| `memoria_geodb_core/tests/canonical_spatial_test.rs` | Verification tests | **YES** | None | Verified ✓ |
| `geographdb_prototype/src/spatial/mod.rs` | Re-export shim | **YES** - Pure re-exports | None | Verified ✓ |
| `geographdb_prototype/src/spatial/octree.rs` | Re-export shim | **YES** - Re-exports from spatial core | None | Verified ✓ |
| `geographdb_prototype/src/engine/spatial/mod.rs` | Engine spatial joins | **YES** - Uses `BoundingBox` from `spatial::octree` | None | Verified ✓ |
| `geographdb_prototype/src/planner.rs` | Query planner | **YES** - Uses `BoundingBox` from spatial | None | Verified ✓ |
| `geographdb_prototype/src/cache/l1_spatial_cache.rs` | L1 cache | **YES** - Uses `NodePoint` directly from `memoria_spatial_core` | None | Verified ✓ |
| `geographdb_prototype/src/storage/data_structures.rs` | Storage format | **YES** - Re-exports `NodePoint`; has storage `OctreeNode` | **LOW** - Naming collision with runtime `OctreeNode` | Documented |
| `geographdb_prototype/src/storage/manager.rs` | Storage manager | **YES** - Uses `OctreeHeader` (storage header, not spatial type) | None | Domain-specific |
| `geographdb_prototype/src/acceleration/*.rs` | MVCC acceleration | **YES** - Uses `Octree`/`BoundingBox` from spatial | None | Verified ✓ |
| `geographdb_prototype/src/api/*.rs` | API layer | **YES** - Uses spatial types from spatial module | None | Verified ✓ |
| `geographdb_prototype/src/mvcc/coordinator.rs` | MVCC coordinator | **YES** - Uses spatial types from spatial module | None | Verified ✓ |
| Examples/benches | Usage examples | **YES** - All use canonical types via spatial module | None | Verified ✓ |

---

## 3. ENGINE/SPATIAL BOUNDARY REVIEW

### What `src/engine/spatial/mod.rs` Does

This module implements spatial join operations:
- `SpatialJoinEngine` trait for distance and intersect joins
- `SpatialJoinResult` struct for join results
- Helper functions: `point_bounding_box()`, `bboxes_intersect()`

### Is It Clean?

**YES.** The engine/spatial boundary is clean:
- Uses `BoundingBox` from `crate::spatial::octree` (canonical re-export)
- No local wrapper types or aliases
- No coordinate transformation logic
- Direct use of canonical spatial types

### Code Evidence
```rust
// Line 42: Direct import from spatial module
use crate::spatial::octree::BoundingBox;

// Line 195-200: Uses BoundingBox directly
pub fn point_bounding_box(center: Vec3, radius: f32) -> BoundingBox {
    BoundingBox {
        min: Vec3::new(center.x - radius, center.y - radius, center.z - radius),
        max: Vec3::new(center.x + radius, center.y + radius, center.z + radius),
    }
}
```

### What Was Changed

Added documentation to `src/spatial/mod.rs` clarifying storage vs runtime types:
```rust
//! ## Storage vs Runtime Types
//!
//! Note: `storage/data_structures.rs` contains storage-format structs like
//! `OctreeNode` (on-disk format) that are distinct from runtime spatial types.
//! These are storage implementation details, not spatial substrate types.
```

---

## 4. STORAGE/RUNTIME NAMING REVIEW

### Storage Format Structs That Could Be Confused

| Storage Struct | Location | Purpose | Status |
|----------------|----------|---------|--------|
| `OctreeNode` | `storage/data_structures.rs:47` | On-disk octree node format (48 bytes, Pod) | **POTENTIAL CONFUSION** - Same name as runtime `OctreeNode` |
| `OctreeHeader` | `storage/manager.rs:75` | File header for octree storage segment | Domain-specific, clear purpose |
| `NodesHeader` | `storage/manager.rs:56` | File header for nodes segment | Domain-specific, clear purpose |

### Runtime (Canonical) Types

| Runtime Struct | Location | Purpose |
|----------------|----------|---------|
| `OctreeNode` | `memoria_spatial_core/src/octree.rs:119` | Runtime octree traversal node (has `Vec<NodePoint>`, `children: Option<[Box<OctreeNode>; 8]>`) |
| `Octree` | `memoria_spatial_core/src/octree.rs:339` | Runtime octree container |
| `BoundingBox` | `memoria_spatial_core/src/octree.rs:27` | Runtime AABB for spatial queries |

### Decision

**LEFT AS-IS** with documentation added to `spatial/mod.rs` explaining the distinction.

**Justification:**
1. The storage `OctreeNode` is a persistent format struct (`#[repr(C)]` + `Pod`)
2. The runtime `OctreeNode` is a heap-allocated traversal structure
3. They serve completely different purposes
4. Renaming would be a breaking change to storage format
5. Both are used in different contexts (storage I/O vs query processing)

**Mitigation:** Documentation added to warn about the distinction.

---

## 5. HOT-PATH DISCIPLINE

### Repacking/Conversion/Indirection Found?

**NO ISSUES FOUND.**

All hot-path consumers use canonical types directly:

| Hot Path | Type Usage | Status |
|----------|------------|--------|
| `cache/l1_spatial_cache.rs` | Uses `NodePoint` directly from `memoria_spatial_core` | ✓ Clean |
| `engine/spatial/mod.rs` | Uses `BoundingBox` from spatial module | ✓ Clean |
| `planner.rs` | Uses `BoundingBox` from spatial module | ✓ Clean |
| `acceleration/*.rs` | Uses `Octree`/`BoundingBox` from spatial module | ✓ Clean |
| `storage/node_store.rs` | Uses `Octree` from spatial module | ✓ Clean |

### No Conversion Layers

Verified via grep:
```bash
$ rg "impl From.*NodePoint|impl Into.*NodePoint" crates/ --type rust
# No matches - no conversion layers exist
```

### No Unnecessary Cloning

All consumers pass spatial types by reference where appropriate:
- `BoundingBox` is `Copy` (cheap, passed by value)
- `NodePoint` is used via `Arc<NodePoint>` in cache
- `Octree` is passed by mutable reference for operations

---

## 6. CHANGES MADE

| File | Change | Reason |
|------|--------|--------|
| `geographdb_prototype/src/spatial/mod.rs` | Added "Storage vs Runtime Types" documentation section | Clarify naming collision between storage-format and runtime types |

**No other changes were required.** All consumers were already correctly using canonical spatial types.

---

## 7. BUILD/TEST EVIDENCE

### Commands Run:
```bash
$ cargo check --workspace
# No errors

$ cargo test -p memoria_spatial_core
running 47 tests
test result: ok. 47 passed; 0 failed

$ cargo test -p memoria_geodb_core
running 16 tests
test result: ok. 16 passed; 0 failed
```

### Grep Verification:
```bash
# Verify no duplicate struct definitions outside spatial core
$ rg "struct NodePoint|struct ChunkId|..." crates/ --type rust
# Result: Only memoria_spatial_core has runtime spatial types

# Verify no type aliases
$ rg "type NodePoint|type ChunkId|..." crates/ --type rust
# Result: No matches

# Verify no conversion layers
$ rg "impl From.*NodePoint|impl Into.*NodePoint" crates/ --type rust
# Result: No matches
```

### Unrelated Failures:
- `discrete_gpu_detection` test fails due to missing `rocm-acceleration` feature (pre-existing, unrelated)

---

## 8. FOLLOW-UP

1. **Storage-format naming (optional):** Consider renaming `storage/data_structures.rs::OctreeNode` to `OctreeNodeStorage` or `StoredOctreeNode` in a future storage format version to eliminate naming collision.

2. **Engine spatial optimization:** The `engine/spatial/mod.rs` has a comment about "Dual-octree traversal for O(N log M) complexity" - this is future work, not a drift issue.

3. **Monitor new consumers:** When adding new modules that consume spatial types, ensure they import from `crate::spatial` or `memoria_spatial_core` directly, not from `storage/data_structures`.

4. **Documentation maintenance:** Keep the storage vs runtime type documentation in `spatial/mod.rs` current if storage format changes.

5. **No immediate action required:** The geometric spatial side is now complete and stable. Ready to move on to higher-level Memoria block-contract design.

---

## SUMMARY

**All meaningful spatial consumers are aligned to the canonical substrate.**

- ✓ Engine boundary is clean
- ✓ Storage boundary is clean (with documented naming caveat)
- ✓ Cache uses canonical types directly
- ✓ Query planner uses canonical types directly
- ✓ No conversion layers
- ✓ No duplicate definitions
- ✓ No hot-path drift

**The geometric spatial substrate is complete and hardened against future drift.**
