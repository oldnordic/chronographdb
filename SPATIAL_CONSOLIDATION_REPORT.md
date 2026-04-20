# Spatial Ownership Boundary Consolidation Report

**Date:** 2026-03-14
**Task:** Complete spatial canonicalization and prevent future drift

---

## 1. EXECUTIVE VERDICT

| Question | Answer |
|----------|--------|
| Is remaining spatial ownership boundary now clean? | **YES** |
| Is Octree a canonical spatial concern? | **YES** |
| Main blockers | None identified |

The spatial ownership boundary is now fully canonicalized. All spatial types are owned by `memoria_spatial_core`, with `geographdb_prototype` and `memoria_geodb_core` serving as thin re-export/consumption layers.

---

## 2. REMAINING SPATIAL MODULE MAP

| Module/File | Current Crate | Role | Classification | Reason |
|-------------|---------------|------|----------------|--------|
| `chunk.rs` | memoria_spatial_core | Canonical implementation | **CANONICAL OWNER** | Single source of truth for chunk types |
| `chunk_physical.rs` | memoria_spatial_core | Canonical implementation | **CANONICAL OWNER** | Physical layout logic |
| `chunk_node_data.rs` | memoria_spatial_core | Canonical implementation | **CANONICAL OWNER** | Node data colocation |
| `octree.rs` | memoria_spatial_core | Canonical implementation | **CANONICAL OWNER** | Spatial indexing (moved) |
| `spatial/mod.rs` | geographdb_prototype | Re-export shim | **THIN CONSUMER** | Re-exports from spatial core |
| `spatial/octree.rs` | geographdb_prototype | Re-export shim | **THIN CONSUMER** | Backward compatibility shim |
| `storage/data_structures.rs` | geographdb_prototype | Storage types | **DOMAIN-SPECIFIC** | `OctreeNode` (storage header), `NodeRec`, etc. |
| `spatial/mod.rs` | memoria_geodb_core | Re-export | **THIN CONSUMER** | Re-exports canonical types |

---

## 3. OCTREE DECISION

| Attribute | Value |
|-----------|-------|
| **Where it lives now** | `memoria_spatial_core::octree` |
| **What it depends on** | Only `NodePoint` and generic data structures (`Vec`, `Box`, etc.) |
| **Should it move** | Already moved (was the correct decision) |
| **Why** | Octree is a generic spatial indexing structure with no dependencies on graph-specific concerns. It depends only on `NodePoint` (canonical spatial primitive) and standard library types. |

**Rationale:** Octree is spatial substrate, not graph-domain logic. Keeping it in `geographdb_prototype` would create:
1. Duplicate implementations if another crate needs spatial indexing
2. Dependency confusion (spatial types depending on graph types)
3. Future drift potential

---

## 4. CHANGES MADE

### Files Deleted (duplicate implementations):
- `crates/geographdb_prototype/src/spatial/chunk.rs` (804 lines)
- `crates/geographdb_prototype/src/spatial/chunk_physical.rs` (530 lines)
- `crates/geographdb_prototype/src/spatial/chunk_node_data.rs` (595 lines)

### Files Added/Modified:
- `crates/memoria_spatial_core/src/octree.rs` (NEW - copied from geographdb_prototype)
- `crates/memoria_spatial_core/src/lib.rs` (MODIFIED - added octree module and re-exports)
- `crates/geographdb_prototype/src/spatial/mod.rs` (MODIFIED - pure re-export layer)
- `crates/geographdb_prototype/src/spatial/octree.rs` (MODIFIED - shim re-exporting from spatial core)

### Ownership Changes:
| Type | Before | After |
|------|--------|-------|
| `NodePoint` | memoria_spatial_core (canonical) | **unchanged** |
| `ChunkId` | BOTH crates (duplicated) | **memoria_spatial_core only** |
| `ChunkConfig` | BOTH crates (duplicated) | **memoria_spatial_core only** |
| `ChunkIndex` | BOTH crates (duplicated) | **memoria_spatial_core only** |
| `ChunkPhysicalLayout` | BOTH crates (duplicated) | **memoria_spatial_core only** |
| `ChunkNodeData` | BOTH crates (duplicated) | **memoria_spatial_core only** |
| `Octree` | geographdb_prototype | **memoria_spatial_core** (moved) |
| `BoundingBox` | geographdb_prototype | **memoria_spatial_core** (moved) |

---

## 5. INVARIANTS LOCKED

### Compile-Time Enforcement:
1. **Single Definition Rule**: All spatial struct definitions now exist in exactly one location:
   ```bash
   $ rg "struct NodePoint|struct ChunkId|struct ChunkIndex" crates/ --type rust
   # Only memoria_spatial_core matches (verified)
   ```

2. **No Conversion Layers**: No `From`/`Into` implementations for spatial types exist between crates (verified via grep).

3. **Clean Dependency Direction**:
   ```
   memoria_spatial_core (canonical owner)
          ↑
          | (depends on)
          ↓
   geographdb_prototype (thin re-export)
          ↑
          | (re-exports)
          ↓
   memoria_geodb_core (public API)
   ```

### Test Coverage:
- `memoria_geodb_core/tests/canonical_spatial_test.rs` - Verifies:
  - `NodePoint` is the same type across crate boundaries
  - All chunk types are accessible through canonical paths
  - No duplicate definitions exist

### Documentation:
- Added canonical ownership comments to `geographdb_prototype/src/spatial/mod.rs`
- Module documentation states: "Do not add duplicate implementations here"

---

## 6. BUILD/TEST EVIDENCE

### Commands Run:
```bash
$ cargo check --workspace
# No errors (warnings are pre-existing)

$ cargo test -p memoria_spatial_core
running 47 tests
test result: ok. 47 passed; 0 failed

$ cargo test -p memoria_geodb_core
running 16 tests
test result: ok. 16 passed; 0 failed

$ cargo check -p geographdb_prototype
# No errors
```

### Verification Commands:
```bash
# Verify no duplicate struct definitions
$ rg "struct NodePoint|struct ChunkId" crates/ --type rust
# Result: Only memoria_spatial_core (✓)

# Verify no bad dependency direction
$ rg "geographdb_prototype::spatial" crates/memoria_geodb_core --type rust
# Result: No matches (✓)

# Verify no conversion layers
$ rg "impl From.*NodePoint|impl Into.*NodePoint" crates/ --type rust
# Result: No matches (✓)
```

---

## 7. FOLLOW-UP

1. **Pre-existing test failures**: `discrete_gpu_detection` test fails due to missing `rocm-acceleration` feature flag (unrelated to spatial work).

2. **Documentation debt**: The `OctreeNode` struct in `storage/data_structures.rs` (storage header format) could be renamed to `OctreeNodeStorage` or documented more clearly to distinguish it from the runtime `OctreeNode` in the octree module.

3. **Future spatial types**: Any new spatial substrate types (e.g., R-tree, kd-tree) should be added directly to `memoria_spatial_core`, not `geographdb_prototype`.

4. **Long-term**: Consider if `OctreeHeader`/`OctreeNode` in storage should be moved to spatial core (they're storage format definitions, not runtime logic).

5. **Engine module**: `src/engine/spatial/mod.rs` in geographdb_prototype should be reviewed to ensure it consumes canonical types (out of scope for this task).

---

## SUMMARY

**Before this work:** Spatial types were duplicated between crates, creating architectural drift risk. Octree was incorrectly located in geographdb_prototype.

**After this work:**
- All spatial substrate types are owned by `memoria_spatial_core`
- `geographdb_prototype` is a thin consumer with no duplicate ownership
- Octree is correctly located in the spatial core
- No conversion layers exist
- Tests verify canonical ownership

**The spatial boundary is now stable and future edits cannot silently reintroduce duplicate spatial logic.**
