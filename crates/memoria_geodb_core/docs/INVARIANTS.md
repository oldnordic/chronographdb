# Invariants

Engineering invariants for `memoria_geodb_core`. Violating these may cause incorrect behavior.

---

## 1. Private/Internal Status Invariant

**Invariant:** This crate is strictly internal to the Memoria/GeoMetriDB project.

**Evidence:**
- `publish = false` in `Cargo.toml`
- No crates.io registration
- Path dependency only

**Consequences of violation:**
- External code depending on this crate will break without notice
- Breaking changes will not follow semver
- No support for external usage

**Enforcement:**
- Code review: ensure no external-facing documentation
- Cargo.toml: `publish = false` (cargo will reject publish)

---

## 2. Source-of-Truth Invariant

**Invariant:** The single source of truth for storage, MVCC, and spatial algorithms is `geographdb_prototype`.

**This crate's role:**
- Thin wrapper only
- Re-exports types from `geographdb_prototype`
- Does not fork or duplicate implementation

**Consequences of violation:**
- Divergence between crates
- Bug fixes must be applied in multiple places
- Maintainers lose confidence in which code is authoritative

**Enforcement:**
- All types except `MemoriaDb` and `OpenMode` are re-exports
- No `mod` definitions except re-export modules

---

## 3. Chunk Identity Invariant

**Invariant:** `ChunkId` is deterministically derived from spatial position.

```
∀ position, chunk_size: chunk_for_point(position, chunk_size) → ChunkId
Same position + same chunk_size → Same ChunkId (always)
```

**Critical for:**
- Node-to-chunk mapping consistency
- Spatial query correctness
- Distributed systems (if multi-node Memoria)

**Implementation:**
```rust
// chunk_for_point implementation (in geographdb_prototype)
ChunkId::new(
    (point.x / chunk_size).floor() as i32,
    (point.y / chunk_size).floor() as i32,
    (point.z / chunk_size).floor() as i32,
)
```

**Consequences of violation:**
- Nodes would appear in wrong chunks after reopen
- Spatial queries would return incorrect results
- HOT/WARM/COLD tiering would misplace data

---

## 4. Chunk Size Consistency Invariant

**Invariant:** All spatial structures (`ChunkIndex`, `ChunkPhysicalLayout`, `ChunkNodeData`) for a given database must use the same `ChunkConfig`.

**Violating example:**
```rust
// WRONG - mixing chunk sizes
let index = db.build_chunk_index(ChunkConfig::with_size(1.0));
let layout = db.build_physical_layout(&index); // ok
let data = db.build_node_data(&nodes, |_| 0, ChunkConfig::with_size(2.0)); // WRONG!
```

**Consequences:**
- Node-to-chunk mapping inconsistency
- `node_data` lookups return wrong chunks
- Silent data corruption in spatial queries

**Enforcement:**
- Documented in MANUAL.md
- Future: could add runtime config checking

---

## 5. Physical Layout Derived Invariant

**Invariant:** `ChunkPhysicalLayout` is purely derived from `ChunkIndex`. No additional state.

```
ChunkPhysicalLayout::from_chunk_index(index) = f(index)
```

**Implication:**
- No need to persist physical layout
- Can always reconstruct from chunk index
- Sorting is deterministic (stable sort by node ID)

**Consequences of violation:**
- If persisted layout differs from derived layout, undefined behavior
- Reconstruction may produce different order if sort unstable

---

## 6. Node Data Colocation Invariant

**Invariant:** `ChunkNodeData` is derived from node data, not persisted.

```
ChunkNodeData::from_nodes(nodes, flags_fn, config) = f(nodes, flags_fn, config)
```

**Implication:**
- Must be rebuilt after reopen
- `flags_fn` must be deterministic (same inputs → same flags)
- Node order within chunk is insertion order, not sorted

**Critical note:** Use `from_nodes()`, NOT `from_physical_layout()` with O(n) lookup:

```rust
// WRONG - O(n²) construction
let physical = ChunkPhysicalLayout::from_chunk_index(&index);
let data = ChunkNodeData::from_physical_layout(&physical, |id| {
    nodes.iter().find(|n| n.id == id).map(...) // O(n) per node!
}, config);

// CORRECT - O(n) construction
let data = ChunkNodeData::from_nodes(&nodes, |_| 0, config);
```

**Consequences of O(n²) usage:**
- 10K nodes: 15ms → acceptable
- 100K nodes: 1600ms → unacceptable
- 1M nodes: hours → unusable

---

## 7. Reopen Idempotency Invariant

**Invariant:** Reopening a database produces the same logical state as before close.

```
open(path) → close() → open(path) → same node_count, same data
```

**Verified by:**
- `test_create_and_open` — node count preserved
- `test_open_modes` — data stable across multiple opens

**Current behavior:**
- Reopen is O(n) where n = node count
- 10K nodes: ~0.83ms
- 100K nodes: ~7.7ms
- 1M nodes: ~77ms (projected)

**Not guaranteed:**
- Spatial structures (must be rebuilt)
- Octree state (rebuilt during open)
- Cache state

---

## 8. Bootstrap Data Invariant

**Invariant:** New databases contain 648 bootstrap nodes.

**Reason:** `geographdb_prototype::build_store()` creates test data.

**Implication:**
- Empty database has node_count = 648, not 0
- Memoria must account for this or clear data on create

**Future:** May be removed if `build_store` changes.

---

## 9. Re-export Immutability Invariant

**Invariant:** Re-exported types maintain their semantics from `geographdb_prototype`.

**If `geographdb_prototype` changes:**
- `NodeRec` fields may change
- `ChunkIndex` internals may change
- MVCC semantics may change

**Implication:**
- This crate does not insulate Memoria from upstream changes
- Memoria depends directly on `geographdb_prototype` behavior
- Upstream breaking changes propagate immediately

---

## 10. No Concurrency Guarantees Invariant

**Invariant:** This crate does not provide documented concurrency guarantees.

**Current state:**
- `MemoriaDb` contains `Store` which contains `StorageManager`
- `StorageManager` uses `parking_lot::Mutex` for some operations
- No documented thread-safety contract

**Assumption:** Single-threaded access unless explicitly documented otherwise.

**Future:** May add concurrency documentation based on `geographdb_prototype` guarantees.

---

## 11. Sync/Checkpoint No-op Invariant

**Invariant:** `MemoriaDb::sync()` and `MemoriaDb::checkpoint()` are currently no-ops.

**Code:**
```rust
pub fn sync(&self) -> Result<()> {
    Ok(()) // No-op
}

pub fn checkpoint(&self) -> Result<()> {
    Ok(()) // No-op
}
```

**Reason:** `Store` does not expose sync/checkpoint methods.

**Implication:**
- Calling these does not guarantee durability
- WAL replay still provides crash recovery (handled by StorageManager)
- Do not rely on these for explicit durability

---

## 12. Benchmark Validity Invariant

**Invariant:** Benchmark numbers are valid only for the measured code paths and hardware.

**Measured:**
- Reopen timing: `build_store()` + derived structure construction
- Chunk operations: `ChunkIndex::from_nodes()`, `ChunkNodeData::from_nodes()`
- Locality queries: neighborhood lookups with pre-built index

**Not measured:**
- End-to-end Memoria workload
- Concurrent access patterns
- Network/distributed scenarios

**Implication:**
- Real-world performance may differ
- Benchmarks are microbenchmarks, not production profiling
- Use as relative indicators, not absolute guarantees

---

## Checklist for Future LLMs

When modifying this crate, verify:

- [ ] `publish = false` remains in Cargo.toml
- [ ] No new implementation duplicated from `geographdb_prototype`
- [ ] All new types documented in API.md
- [ ] Chunk size consistency maintained in examples
- [ ] `from_nodes()` used, not `from_physical_layout()` with O(n) lookup
- [ ] Tests verify reopen idempotency
- [ ] Benchmark claims backed by evidence in `docs/BENCHMARKS.md`

---

*Violate these invariants at your own risk. This crate is internal; breaking changes are expected.*
